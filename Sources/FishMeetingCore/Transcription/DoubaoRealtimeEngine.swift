import AVFAudio
import Foundation
import Synchronization

protocol DoubaoSocket: Sendable {
  func send(_ text: String) async throws
  func receive() async throws -> URLSessionWebSocketTask.Message
  func cancel()
}

final class LiveDoubaoSocket: DoubaoSocket {
  let session: URLSession
  let task: URLSessionWebSocketTask

  init(_ request: URLRequest) {
    session = URLSession(configuration: .ephemeral, delegate: DoubaoNoRedirect(), delegateQueue: nil)
    task = session.webSocketTask(with: request)
    task.resume()
  }

  private func translated(_ error: Error) -> Error {
    if let code = (task.response as? HTTPURLResponse)?.statusCode, [401, 403, 429].contains(code) {
      return DoubaoRealtimeProtocol.Failure.rejected
    }
    return error
  }
  func send(_ text: String) async throws {
    do { try await task.send(.string(text)) } catch { throw translated(error) }
  }
  func receive() async throws -> URLSessionWebSocketTask.Message {
    do { return try await task.receive() } catch { throw translated(error) }
  }
  func cancel() {
    task.cancel(with: .goingAway, reason: nil)
    session.invalidateAndCancel()
  }
  deinit { cancel() }
}

/// One independent socket per active source. Capture callbacks only copy into bounded queues.
/// Conversion, network waits and draining the last utterance all happen away from capture.
public final class DoubaoRealtimeEngine: LiveDecodeObservationProviding, LiveEngineEventProviding {
  public static let providerID = "volcengine-doubao-realtime"
  public static let model = "seed-asr-realtime-2.0"
  typealias SocketFactory = @Sendable (URLRequest) -> any DoubaoSocket
  private typealias Wire = DoubaoRealtimeProtocol
  private let output = AsyncStream.makeStream(of: TranscriptSegment.self)
  private let observations = LiveDecodeObservationChannel()
  private let audioEnds = Mutex<[AudioSource: TimeInterval]>([:])

  public var decodeObservations: AsyncStream<LiveDecodeObservation> { observations.observations }

  public func inputAudioEnd(for source: AudioSource) -> TimeInterval? {
    audioEnds.withLock { $0[source] }
  }

  private let notices = AsyncStream.makeStream(of: LiveEngineEvent.self)
  private let options: DoubaoLiveOptions
  private let archive: LiveReplayArchive
  private let request: URLRequest
  private let connect: SocketFactory
  private let workers = Mutex<[AudioSource: Worker]>([:])
  public var results: AsyncStream<TranscriptSegment> { output.stream }
  public var engineEvents: AsyncStream<LiveEngineEvent> { notices.stream }
  public let usesCaptureTime = true

  public convenience init(apiKey: String) throws {
    try self.init(apiKey: apiKey, options: .load())
  }

  init(apiKey: String, archive: LiveReplayArchive? = nil, options: DoubaoLiveOptions = .init(),
       connect: @escaping SocketFactory = { LiveDoubaoSocket($0) }) throws {
    self.options = options
    self.archive = archive ?? LiveReplayArchive(rate: options.rate)
    self.request = try Wire.request(key: apiKey)
    self.connect = connect
  }

  private struct Input: Sendable {
    let audio: SendablePCMBuffer
    let time: Double
  }

  private struct Worker: Sendable {
    let queue: AsyncStream<Input>.Continuation
    let task: Task<Void, Never>
  }

  public func start(language: MeetingLanguage) async throws {
    try workers.withLock { workers in
      guard workers.isEmpty else { throw TranscriberEngineError.invalidState("豆包速记正在运行") }
      for source in AudioSource.allCases {
        let (stream, queue) = AsyncStream.makeStream(of: Input.self, bufferingPolicy: .bufferingNewest(500))
        let track = Track(source: source, archive: archive, options: options, request: request, connect: connect,
                          output: output.continuation, observations: observations, notices: notices.continuation)
        let task = Task.detached(priority: .userInitiated) { await track.run(stream) }
        workers[source] = Worker(queue: queue, task: task)
      }
    }
  }

  public func feed(_ pcmBuffer: AVAudioPCMBuffer, source: AudioSource, at captureTime: TimeInterval) throws {
    guard pcmBuffer.frameLength > 0 else { return }
    guard let queue = workers.withLock({ $0[source]?.queue }) else {
      throw TranscriberEngineError.invalidState("豆包速记尚未启动或已经停止")
    }
    let input = Input(audio: try SendablePCMBuffer(copying: pcmBuffer), time: captureTime)
    // Track submitted capture time, not the server's delayed transcript. Changing
    // aliases mid-call must not replay a mention from already submitted audio.
    let end = captureTime + Double(pcmBuffer.frameLength) / pcmBuffer.format.sampleRate
    audioEnds.withLock { ends in ends[source] = max(ends[source] ?? end, end) }
    switch queue.yield(input) {
    case .dropped:
      notices.continuation.yield(.cloudInterruption(source, .backlog))
    case .terminated: throw Wire.Failure.interrupted
    default: break
    }
  }

  public func stop() async {
    let active = workers.withLock { workers in
      defer { workers.removeAll() }
      return Array(workers.values)
    }
    for worker in active { worker.queue.finish() }
    let deadline = Task {
      try await Task.sleep(for: .seconds(7))
      for worker in active { worker.task.cancel() }
    }
    defer { deadline.cancel() }
    for worker in active { await worker.task.value }
    observations.finish()
    output.continuation.finish()
    notices.continuation.finish()
  }

  private struct Track: Sendable {
    let source: AudioSource
    let archive: LiveReplayArchive
    let options: DoubaoLiveOptions
    let request: URLRequest
    let connect: SocketFactory
    let output: AsyncStream<TranscriptSegment>.Continuation
    let observations: LiveDecodeObservationChannel
    let notices: AsyncStream<LiveEngineEvent>.Continuation

    func run(_ inputs: AsyncStream<Input>) async {
      let rate = Double(options.rate.rawValue)
      let bytesPerSecond = rate * 2
      let packetBytes = options.rate.rawValue * 80 / 1000 * 2
      guard let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: rate,
                                       channels: 1, interleaved: false) else { return }
      let converter = PCMBufferConverter(outputFormat: format, primeMethod: .none)
      var pending = Data()
      var connection: Connection?
      var expectedTime: Double?
      var failures = 0
      var reportedBacklog = false
      defer { connection?.cancel() }
      for await input in inputs {
        if Task.isCancelled { break }
        do {
          if let expectedTime, abs(input.time - expectedTime) > 0.35 {
            // A muted source or suspended capture may resume at a different meeting offset.
            await connection?.finish(tail: pending)
            pending.removeAll()
            connection = nil
          }
          let audio = try converter.convert(input.audio.value)
          guard let samples = audio.int16ChannelData?[0], audio.frameLength > 0 else { continue }
          let count = Int(audio.frameLength)
          archive.append(Data(bytes: samples, count: count * 2), source: source, at: input.time)
          let start = input.time - Double(pending.count) / bytesPerSecond
          expectedTime = input.time + Double(count) / rate
          pending.append(UnsafeRawBufferPointer(start: samples, count: count * 2).bindMemory(to: UInt8.self))
          // 80 ms of mono PCM16, little-endian. Keep the tail for session.close.
          var offset = 0
          while pending.count >= packetBytes {
            if connection == nil {
              let current = Connection(socket: connect(request), track: self, origin: start + Double(offset) / bytesPerSecond)
              connection = current
              try await current.open()
            }
            guard let current = connection else { throw Wire.Failure.interrupted }
            try await current.append(Data(pending.prefix(packetBytes)))
            pending.removeFirst(packetBytes)
            offset += packetBytes
            failures = 0
            reportedBacklog = false
          }
        } catch {
          connection?.cancel()
          connection = nil
          pending.removeAll()
          if Task.isCancelled { break }
          if case Wire.Failure.rejected = error {
            notices.yield(.cloudInterruption(source, .rejected))
            return
          }
          failures += 1
          if !reportedBacklog {
            let issue: LiveTranscriptionIssue
            if case Wire.Failure.invalidMessage = error { issue = .invalidResponse }
            else { issue = .connection }
            notices.yield(.cloudInterruption(source, issue))
            reportedBacklog = true
          }
          try? await Task.sleep(for: .milliseconds(min(3000, 250 * failures)))
        }
      }
      if !Task.isCancelled { await connection?.finish(tail: pending) }
    }
  }

  /// Sender is owned by one track. The read loop has its own timeline and signals closure via state.
  private final class Connection: Sendable {
    private struct State: Sendable {
      var seconds: Double = 0
      var ended = false
      var denied = false
      var reader: Task<Void, Never>?
    }
    private let state = Mutex(State())
    let socket: any DoubaoSocket
    let track: Track
    let origin: Double

    init(socket: any DoubaoSocket, track: Track, origin: Double) {
      self.socket = socket
      self.track = track
      self.origin = origin
    }

    func open() async throws {
      let timeout = Task {
        try await Task.sleep(for: .seconds(10))
        socket.cancel()
      }
      defer { timeout.cancel() }
      try await withTaskCancellationHandler {
        try await socket.send(Wire.command("session.create", options: track.options))
        let first = try Wire.Event.decode(try await socket.receive())
        guard first.type == "session.created" else { throw Wire.Failure.invalidMessage }
      } onCancel: { self.socket.cancel() }
      let reader = Task { await self.listen() }
      state.withLock { $0.reader = reader }
    }

    func listen() async {
      var timeline = Wire.Timeline(source: track.source, origin: origin, archive: track.archive, options: track.options)
      defer {
        state.withLock { $0.ended = true }
        socket.cancel()
      }
      do {
        while !Task.isCancelled {
          let event = try Wire.Event.decode(try await socket.receive())
          if event.type == "session.closed" { return }
          for segment in timeline.acceptAll(event, sentSeconds: state.withLock({ $0.seconds })) {
            // RecordingSession consumes only the observations stream, including
            // its embedded transcript. File import consumes only results. Never
            // accumulate a second, unread copy of a long meeting.
            if track.observations.hasConsumer {
              track.observations.yield(LiveDecodeObservation(
                source: segment.source, kind: segment.isFinal ? .final : .partial,
                decodedRange: segment.t0...max(segment.t0, segment.t1),
                text: segment.text, emittedSegment: segment
              ))
            } else {
              track.output.yield(segment)
            }
          }
        }
      } catch {
        if case Wire.Failure.rejected = error { state.withLock { $0.denied = true } }
      }
    }

    func append(_ data: Data) async throws {
      try state.withLock { state in
        if state.denied { throw Wire.Failure.rejected }
        if state.ended { throw Wire.Failure.interrupted }
        state.seconds += Double(data.count) / Double(track.options.rate.rawValue * 2)
      }
      try await withTaskCancellationHandler {
        try await socket.send(Wire.command("input_audio_buffer.append", audio: data))
      } onCancel: { self.socket.cancel() }
    }

    func finish(tail: Data) async {
      let timeout = Task {
        try await Task.sleep(for: .seconds(4))
        self.cancel()
      }
      defer { timeout.cancel(); cancel() }
      await withTaskCancellationHandler {
        do {
          if !tail.isEmpty { try await append(tail) }
          try await socket.send(Wire.command("session.close"))
          let reader = state.withLock { $0.reader }
          await reader?.value
        } catch {
          track.notices.yield(.cloudInterruption(track.source, .finalPhrase))
        }
      } onCancel: { self.cancel() }
    }

    func cancel() {
      state.withLock { $0.reader }?.cancel()
      socket.cancel()
    }
  }
}
