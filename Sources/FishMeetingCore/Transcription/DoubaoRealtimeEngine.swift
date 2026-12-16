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
  private let keywords: [String]
  private let archive: LiveReplayArchive
  private let request: URLRequest
  private let connect: SocketFactory
  private let ledger: DiagnosticEventLedger
  private let meetingHash: String?
  private let workers = Mutex<[AudioSource: Worker]>([:])
  public var results: AsyncStream<TranscriptSegment> { output.stream }
  public var engineEvents: AsyncStream<LiveEngineEvent> { notices.stream }
  public let usesCaptureTime = true

  public convenience init(apiKey: String) throws {
    try self.init(apiKey: apiKey, options: .load())
  }

  init(apiKey: String, archive: LiveReplayArchive? = nil, options: DoubaoLiveOptions = .init(),
       keywords: [String] = [], meetingHash: String? = nil, ledger: DiagnosticEventLedger = .shared,
       connect: @escaping SocketFactory = { LiveDoubaoSocket($0) }) throws {
    self.keywords = keywords
    self.meetingHash = meetingHash
    self.ledger = ledger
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
        let track = Track(source: source, archive: archive, options: options, keywords: keywords,
                          request: request, connect: connect,
                          output: output.continuation, observations: observations, notices: notices.continuation,
                          ledger: ledger, meetingHash: meetingHash)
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
    let keywords: [String]
    let request: URLRequest
    let connect: SocketFactory
    let output: AsyncStream<TranscriptSegment>.Continuation
    let observations: LiveDecodeObservationChannel
    let notices: AsyncStream<LiveEngineEvent>.Continuation

    let ledger: DiagnosticEventLedger
    let meetingHash: String?

    func run(_ inputs: AsyncStream<Input>) async {
      let rate = Double(options.rate.rawValue)
      guard let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: rate,
                                       channels: 1, interleaved: false) else { return }
      let converter = PCMBufferConverter(outputFormat: format, primeMethod: .none)
      var sender = Sender(track: self)
      var expectedTime: Double?
      defer { sender.connection?.cancel() }
      for await input in inputs {
        if Task.isCancelled { break }
        if let expectedTime, abs(input.time - expectedTime) > 0.35 {
          // Never replay through a mute, suspension or a real capture gap.
          await sender.drain()
          if sender.denied { return }
          sender = Sender(track: self)
        }
        do {
          let audio = try converter.convert(input.audio.value)
          guard let samples = audio.int16ChannelData?[0], audio.frameLength > 0 else { continue }
          let pcm = Data(bytes: samples, count: Int(audio.frameLength) * 2)
          archive.append(pcm, source: source, at: input.time)
          expectedTime = input.time + Double(audio.frameLength) / rate
          await sender.feed(pcm, at: input.time)
          if sender.denied { return }
        } catch {
          notices.yield(.cloudInterruption(source, .conversion))
        }
      }
      if !Task.isCancelled { await sender.drain() }
      else { notices.yield(.cloudInterruption(source, .finalPhrase)) }
    }
  }

  /// One serial owner per audio source. Capture continues during retry backoff.
  private struct Sender {
    let track: Track
    var window: DoubaoAudioWindow?
    var connection: Connection?
    var denied = false
    var retryAt = ContinuousClock.now
    var failures = 0
    var overflowReported = false

    mutating func feed(_ pcm: Data, at time: Double) async {
      if window == nil { window = DoubaoAudioWindow(origin: time, rate: track.options.rate.rawValue) }
      if window?.append(pcm) == true, !overflowReported {
        overflowReported = true
        track.notices.yield(.cloudInterruption(track.source, .backlog))
      }
      if ContinuousClock.now >= retryAt { _ = await send(closing: false) }
    }

    mutating func drain() async {
      guard window != nil else { return }
      // An interruption can also be discovered while draining the final phrase.
      for _ in 0..<2 {
        if Task.isCancelled || denied { break }
        if await send(closing: true) { return }
      }
      if !denied { track.notices.yield(.cloudInterruption(track.source, .finalPhrase)) }
    }

    mutating func send(closing: Bool) async -> Bool {
      guard var buffer = window else { return true }
      window = nil
      defer { window = buffer }
      do {
        while let data = buffer.packet(allowTail: closing) {
          try Task.checkCancellation()
          if connection == nil {
            let current = Connection(socket: track.connect(track.request), track: track,
                                     origin: buffer.nextTime, replayMS: buffer.replayMS,
                                     isRetry: failures > 0)
            connection = current
            try await current.open()
          }
          guard let current = connection else { throw Wire.Failure.interrupted }
          try await current.append(data)
          buffer.sent(data)
          if let time = current.finalizedThrough {
            buffer.acknowledge(through: time)
            failures = 0
            overflowReported = false
          }
        }
        if closing {
          try await connection?.finish()
          connection = nil
        }
        return true
      } catch {
        // Settle the old reader before taking the watermark: no late final
        // may race a replacement socket and appear twice in notes or alerts.
        let failed = connection
        connection = nil
        await failed?.abort(error)
        if let time = failed?.finalizedThrough { buffer.acknowledge(through: time) }
        buffer.rewind()
        if Task.isCancelled { return false }
        let issue = failed?.issue ?? .connection
        if issue == .rejected { denied = true }
        if failures == 0 || denied {
          track.notices.yield(.cloudInterruption(track.source, issue))
        }
        failures += 1
        retryAt = .now.advanced(by: .milliseconds(min(3000, 250 * failures)))
        return false
      }
    }
  }

  private final class Connection: Sendable {
    private struct State: Sendable {
      var samples = 0
      var confirmed: Double?
      var failure: LiveTranscriptionIssue?
      var closing = false
      var closed = false
      var reader: Task<Void, Never>?
      var report: DoubaoConnectionReport
      var loggedRecovery = false
      var loggedRequestError = false
      var serverCode: String?
      var reason: String?
    }

    private let state: Mutex<State>
    let socket: any DoubaoSocket
    let track: Track
    let origin: Double
    let isRetry: Bool
    let diagnostics: DoubaoDiagnostics
    var issue: LiveTranscriptionIssue? { state.withLock { $0.failure } }
    var finalizedThrough: Double? { state.withLock { $0.confirmed } }

    init(socket: any DoubaoSocket, track: Track, origin: Double, replayMS: Int, isRetry: Bool) {
      self.isRetry = isRetry
      self.socket = socket
      self.track = track
      self.origin = origin
      diagnostics = DoubaoDiagnostics(ledger: track.ledger, meetingHash: track.meetingHash, source: track.source)
      state = Mutex(State(report: DoubaoConnectionReport(originMS: Int(origin * 1000), replayMS: replayMS)))
    }

    private func log(_ stage: String) {
      let snapshot = state.withLock { ($0.report, $0.reason, $0.serverCode) }
      diagnostics.record(stage, snapshot.0, socket: socket, category: snapshot.1, code: snapshot.2)
    }

    private func fail(_ error: Error, stage: String) {
      state.withLock { s in
        guard s.failure == nil else { return }
        s.reason = stage
        switch error {
        case Wire.Failure.rejected: s.failure = .rejected
        case Wire.Failure.invalidMessage:
          s.failure = .invalidResponse
          s.report.malformedMessages += 1
        default:
          s.failure = .connection
          s.report.networkCode = (error as? URLError)?.errorCode
        }
      }
    }

    private func receive() async throws -> Wire.Event {
      let event = try Wire.Event.parse(try await socket.receive())
      let firstDegradation = state.withLock { s in
        let previous = s.report.firstInvalidWordIndex
        s.report.observe(event)
        if event.isFailure { s.serverCode = event.error?.code }
        return previous == nil && s.report.firstInvalidWordIndex != nil
      }
      if firstDegradation { log("wordTimingFallback") }
      return event
    }

    func open() async throws {
      let timeout = Task {
        try await Task.sleep(for: .seconds(10))
        self.fail(URLError(.timedOut), stage: "openTimeout")
        self.socket.cancel()
      }
      defer { timeout.cancel() }
      do {
        try await withTaskCancellationHandler {
          try await socket.send(Wire.command("session.create", options: track.options, keywords: track.keywords))
          let first = try await receive()
          if first.isFailure { throw Wire.Failure.rejected }
          guard first.type == "session.created" else { throw Wire.Failure.invalidMessage }
        } onCancel: { self.socket.cancel() }
      } catch {
        fail(error, stage: "open")
        throw error
      }
      log("opened")
      let reader = Task { await self.listen() }
      state.withLock { $0.reader = reader }
    }

    func listen() async {
      var timeline = Wire.Timeline(source: track.source, origin: origin, archive: track.archive, options: track.options)
      defer { socket.cancel() }
      do {
        while !Task.isCancelled {
          let event = try await receive()
          if event.type == "session.closed" {
            let requested = state.withLock { s in s.closed = true; return s.closing }
            if !requested { fail(Wire.Failure.interrupted, stage: "remoteClose") }
            else if timeline.hasPendingSpeech { fail(Wire.Failure.interrupted, stage: "missingFinal") }
            return
          }
          if event.isFailure {
            if event.type == "error" {
              // Rejection of one event does not end a running session.
              let alreadyLogged = state.withLock { s in
                defer { s.loggedRequestError = true }
                return s.loggedRequestError
              }
              if !alreadyLogged {
                log("requestError")
                track.notices.yield(.cloudInterruption(track.source, .requestRejected))
              }
              continue
            }
            let retryable = event.type.hasSuffix(".input_audio_transcription.failed")
              || ["audio_input_timeout", "session_expired", "session_conflict", "server_error",
                  "internal_error", "service_unavailable"].contains(event.error?.code ?? "")
            fail(retryable ? Wire.Failure.interrupted : Wire.Failure.rejected, stage: "server")
            return
          }
          let seconds = Double(state.withLock { $0.samples }) / Double(track.options.rate.rawValue)
          let rows = timeline.acceptAll(event, sentSeconds: seconds)
          if event.type.hasSuffix(".completed"), track.source == .others, track.options.text.speakers {
            let counts = timeline.speakerCounts
            state.withLock { $0.report.speakers = counts }
          }
          if timeline.recoveredDraft {
            if state.withLock({ $0.report.partialFallbacks += 1; return $0.report.partialFallbacks == 1 }) {
              log("partialFallback")
              track.notices.yield(.cloudInterruption(track.source, .draftFallback))
            }
          } else if timeline.emptySpeech {
            if state.withLock({ $0.report.emptyFinals += 1; return $0.report.emptyFinals == 1 }) {
              log("emptyFinal")
              track.notices.yield(.cloudInterruption(track.source, .emptyResult))
            }
          }
          for segment in rows {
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
          if let last = rows.filter(\.isFinal).map(\.t1).max() {
            let recovered = state.withLock { s in
              let end = max(s.confirmed ?? origin, min(last, origin + seconds))
              s.confirmed = end
              s.report.finalizedThroughMS = Int(end * 1000)
              guard isRetry, !s.loggedRecovery,
                    end >= origin + Double(s.report.replayMS) / 1000 else { return false }
              s.loggedRecovery = true
              return true
            }
            if recovered {
              log("recovered")
              track.notices.yield(.cloudRecovered(track.source))
            }
          }
        }
      } catch {
        if !Task.isCancelled { fail(error, stage: error is Wire.Failure ? "decode" : "receive") }
      }
    }

    func append(_ data: Data) async throws {
      try state.withLock { s in
        guard !s.closed, s.failure == nil else { throw Wire.Failure.interrupted }
        s.samples += data.count / 2
      }
      try await withTaskCancellationHandler {
        try await socket.send(Wire.command("input_audio_buffer.append", audio: data))
        state.withLock { $0.report.sentMS = $0.samples * 1000 / track.options.rate.rawValue }
      } onCancel: { self.socket.cancel() }
    }

    func finish() async throws {
      let timeout = Task {
        try await Task.sleep(for: .seconds(4))
        self.fail(URLError(.timedOut), stage: "closeTimeout")
        self.cancel()
      }
      defer { timeout.cancel() }
      try await withTaskCancellationHandler {
        let reader = try state.withLock { s in
          guard !s.closed, s.failure == nil else { throw Wire.Failure.interrupted }
          s.closing = true
          return s.reader
        }
        try await socket.send(Wire.command("session.close"))
        await reader?.value
        guard state.withLock({ $0.closed && $0.failure == nil }) else { throw Wire.Failure.interrupted }
        log("closed")
      } onCancel: { self.cancel() }
    }

    func abort(_ error: Error) async {
      fail(error, stage: "send")
      cancel()
      let reader = state.withLock { $0.reader }
      await reader?.value
      log("interrupted")
    }

    func cancel() {
      state.withLock { $0.reader }?.cancel()
      socket.cancel()
    }
  }
}
