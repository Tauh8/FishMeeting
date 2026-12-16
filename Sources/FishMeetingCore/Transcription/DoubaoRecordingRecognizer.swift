import AVFAudio
import Foundation
import Synchronization

/// Separate file session with backpressure. The live capture queue is allowed to drop input when
/// overloaded, but a file import must send every frame and wait for the server's final acknowledgement.
struct DoubaoRecordingRecognizer: Sendable {
  private typealias Wire = DoubaoRealtimeProtocol
  private let keywords: [String]
  private let options: DoubaoLiveOptions
  private let request: URLRequest
  private let connect: DoubaoRealtimeEngine.SocketFactory

  init(apiKey: String, options: DoubaoLiveOptions = .init(), keywords: [String] = [],
       connect: @escaping DoubaoRealtimeEngine.SocketFactory = { LiveDoubaoSocket($0) }) throws {
    // Import decodes the mono M4A produced by PostMeetingAudioCompressor at 16 kHz.
    var options = options
    options.rate = .hz16000
    self.keywords = keywords
    self.options = options
    request = try Wire.request(key: apiKey)
    self.connect = connect
  }

  func recognize(_ audio: URL, progress: @escaping ExternalRecordingImport.Progress) async throws -> [TranscriptSegment] {
    let socket = connect(request)
    defer { socket.cancel() }
    return try await withTaskCancellationHandler {
      let opening = Task {
        try await Task.sleep(for: .seconds(15))
        socket.cancel()
      }
      defer { opening.cancel() }
      try await socket.send(Wire.command("session.create", options: options, keywords: keywords))
      let created = try Wire.Event.decode(try await socket.receive())
      opening.cancel()
      guard created.type == "session.created" else { throw Wire.Failure.invalidMessage }
      let state = Mutex((sent: 0, closing: false))
      let reader = Task { () throws -> [TranscriptSegment] in
        var timeline = Wire.Timeline(source: .others, origin: 0, options: options)
        var result: [TranscriptSegment] = []
        defer { socket.cancel() }
        while true {
          try Task.checkCancellation()
          let event = try Wire.Event.decode(try await socket.receive())
          if event.type == "session.closed" {
            guard state.withLock({ $0.closing }) else { throw ExternalRecordingImport.ImportError.incomplete }
            return result
          }
          let time = state.withLock { Double($0.sent) / 16_000 }
          result.append(contentsOf: timeline.acceptAll(event, sentSeconds: time).filter(\.isFinal))
        }
      }
      defer { reader.cancel() }
      do {
        try await Self.sendFile(audio, to: socket, progress: progress) { count in
          state.withLock { $0.sent = count }
        }
        state.withLock { $0.closing = true }
        let deadline = Task {
          try await Task.sleep(for: .seconds(30))
          socket.cancel()
        }
        defer { deadline.cancel() }
        try await socket.send(Wire.command("session.close"))
        return try await reader.value
      } catch {
        socket.cancel()
        reader.cancel()
        if case .failure(let reason) = await reader.result, reason is Wire.Failure { throw reason }
        throw error
      }
    } onCancel: { socket.cancel() }
  }

  private static func sendFile(
    _ url: URL, to socket: any DoubaoSocket, progress: @escaping ExternalRecordingImport.Progress,
    sent: (Int) -> Void
  ) async throws {
    let file = try AVAudioFile(forReading: url, commonFormat: .pcmFormatInt16, interleaved: false)
    let format = file.processingFormat
    guard format.sampleRate == 16_000, format.channelCount == 1, file.length > 0,
          let pcm = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 1_280)
    else { throw ExternalRecordingImport.ImportError.unreadable }
    let length = Double(file.length)
    var count = 0
    var lastUpdate = -16_000
    var deadline = ContinuousClock.now
    // AVAudioFile may throw nilError on a read past the final AAC packet.
    while file.framePosition < file.length {
      try Task.checkCancellation()
      let remaining = file.length - file.framePosition
      try file.read(into: pcm, frameCount: AVAudioFrameCount(min(remaining, Int64(pcm.frameCapacity))))
      let frames = Int(pcm.frameLength)
      guard frames > 0, let samples = pcm.int16ChannelData?[0] else { break }
      let packet = Data(bytes: samples, count: frames * 2)
      try await Task.sleep(until: deadline, clock: .continuous)
      // Never catch up a long network stall by bursting audio.
      deadline = max(deadline, .now - .milliseconds(5)) + .seconds(Double(frames) / 16_000)
      count += frames
      sent(count)
      try await socket.send(Wire.command("input_audio_buffer.append", audio: packet))
      if count - lastUpdate >= 16_000 {
        lastUpdate = count
        await progress(.streaming(min(0.99, Double(count) / length)))
      }
    }
    // Some AAC files include one priming/padding packet in the nominal sample count.
    guard count > 0, Double(count + 2_112) >= length else { throw ExternalRecordingImport.ImportError.incomplete }
    await progress(.saving)
  }
}
