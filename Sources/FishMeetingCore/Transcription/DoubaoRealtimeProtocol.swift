import Foundation

/// Seed-ASR Realtime JSON (2026). Audio and timestamps are relative to each socket.
enum DoubaoRealtimeProtocol {
  enum Failure: LocalizedError {
    case missingKey, rejected, interrupted, invalidMessage
    var errorDescription: String? {
      switch self {
      case .missingKey: return "请在「模型与服务」为豆包实时转写保存语音 API Key。"
      case .rejected: return "豆包拒绝了转写请求，请检查语音 API Key、服务权限和并发额度。"
      case .interrupted: return "豆包实时转写连接中断，请检查网络。"
      case .invalidMessage: return "豆包实时转写返回了无法识别的数据。"
      }
    }
  }

  static func request(key: String) throws -> URLRequest {
    let token = key.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !token.isEmpty else { throw Failure.missingKey }
    var request = URLRequest(url: URL(string: "wss://openspeech.bytedance.com/api/v3/speech-to-text/realtime")!)
    request.setValue(token, forHTTPHeaderField: "X-Api-Key")
    return request
  }

  static func command(_ type: String, audio: Data? = nil, options: DoubaoLiveOptions = .init()) throws -> String {
    var body: [String: Any] = ["type": type, "event_id": UUID().uuidString]
    if type == "session.create" {
      let input: [String: Any] = [
        "format": ["type": "pcm", "rate": options.rate.rawValue],
        "transcription": ["model": DoubaoRealtimeEngine.model, "delay": options.delay.rawValue],
        "turn_detection": ["type": "server_vad", "silence_duration_ms": min(5000, max(100, options.silenceMS))],
      ]
      body["extension"] = ["request": options.request]
      body["session"] = ["type": "transcription", "audio": ["input": input]] as [String: Any]
    }
    if let audio { body["audio"] = audio.base64EncodedString() }
    return String(decoding: try JSONSerialization.data(withJSONObject: body), as: UTF8.self)
  }

  struct Event: Decodable, Sendable {
    let type: String
    let item_id: String?
    let audio_start_ms: Double?
    let audio_end_ms: Double?
    let partial_transcript: String?
    let transcript: String?
    let usage: Usage?
    let words: [TimedText]?
    let `extension`: Extra?
    struct Extra: Decodable { let segments: [TimedText]? }
    struct TimedText: Decodable {
      let text: String
      let start_ms, end_ms: Double
      let speaker: String?
      enum CodingKeys: CodingKey { case text, start_ms, end_ms, speaker }
      init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        text = try c.decode(String.self, forKey: .text)
        start_ms = try c.decode(Double.self, forKey: .start_ms)
        end_ms = try c.decode(Double.self, forKey: .end_ms)
        speaker = (try? c.decode(String.self, forKey: .speaker)) ??
          (try? c.decode(Int.self, forKey: .speaker)).map(String.init)
      }
    }
    struct Usage: Decodable {
      let audio_duration_ms: Double?
    }
    static func decode(_ message: URLSessionWebSocketTask.Message) throws -> Event {
      let data: Data
      switch message {
      case .data(let value): data = value
      case .string(let text): data = Data(text.utf8)
      @unknown default: throw Failure.invalidMessage
      }
      guard let event = try? JSONDecoder().decode(Event.self, from: data) else {
        throw Failure.invalidMessage
      }
      switch event.type {
      case "session.failed", "error", "conversation.item.input_audio_transcription.failed":
        throw Failure.rejected
      default: return event
      }
    }
  }

  struct Timeline {
    let source: AudioSource
    let origin: TimeInterval
    let archive: LiveReplayArchive
    let options: DoubaoLiveOptions
    private var labels: [String: String] = [:]
    private var starts: [String: Double] = [:]
    private var ends: [String: Double] = [:]
    private var completed: Set<String> = []
    private var previousEnd: TimeInterval = 0

    init(source: AudioSource, origin: TimeInterval, archive: LiveReplayArchive = LiveReplayArchive(),
         options: DoubaoLiveOptions = .init()) {
      self.options = options
      self.archive = archive
      self.source = source
      self.origin = origin
    }

    mutating func accept(_ event: Event, sentSeconds: Double) -> TranscriptSegment? {
      acceptAll(event, sentSeconds: sentSeconds).first
    }

    mutating func acceptAll(_ event: Event, sentSeconds: Double) -> [TranscriptSegment] {
      guard let id = event.item_id, !completed.contains(id) else { return [] }
      switch event.type {
      case "input_audio_buffer.speech_started":
        starts[id] = event.audio_start_ms.map { $0 / 1000 }
        return []
      case "input_audio_buffer.speech_stopped":
        ends[id] = event.audio_end_ms.map { $0 / 1000 }
        return []
      case "conversation.item.input_audio_transcription.partial",
           "conversation.item.input_audio_transcription.completed":
        let final = event.type.hasSuffix(".completed")
        let start = max(0, starts[id] ?? previousEnd)
        let end = max(start, ends[id] ?? event.usage?.audio_duration_ms.map { $0 / 1000 } ?? sentSeconds)
        if final {
          completed.insert(id)
          starts[id] = nil
          ends[id] = nil
          previousEnd = max(end, previousEnd)
        }
        let base = origin
        let words = (options.wordTimestamps ? event.words : nil)?.compactMap { word -> TranscriptWord? in
          guard word.start_ms >= 0, word.end_ms >= word.start_ms else { return nil }
          return TranscriptWord(text: word.text, t0: base + word.start_ms / 1000,
                                t1: base + word.end_ms / 1000)
        }
        if final, let turns = event.extension?.segments, !turns.isEmpty {
          var rows: [TranscriptSegment] = []
          for turn in turns {
            let line = turn.text.split(whereSeparator: { $0.isNewline }).joined(separator: " ")
            guard !line.isEmpty, turn.start_ms >= 0, turn.end_ms > turn.start_ms else { continue }
            let t0 = origin + turn.start_ms / 1000
            let t1 = origin + turn.end_ms / 1000
            var speaker: String?
            // IDs belong to a single connection. Never silently reuse a real name after reconnect.
            if source == .others, options.supportsSpeakers, options.text.speakers,
              let id = turn.speaker, !id.isEmpty, id != "-1" {
              if labels[id] == nil { labels[id] = archive.nextSpeaker() }
              speaker = labels[id]
            }
            rows.append(TranscriptSegment(t0: t0, t1: t1, text: line, isFinal: true,
              source: source, speaker: speaker, words: words?.filter { $0.t0 >= t0 && $0.t0 < t1 }))
          }
          if !rows.isEmpty { return rows }
        }
        // The saved live transcript requires each utterance to be a single line.
        let text = (final ? event.transcript : event.partial_transcript)?
          .split(whereSeparator: { $0.isNewline }).joined(separator: " ")
        guard let text = text?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty
        else { return [] }
        return [TranscriptSegment(
          t0: origin + start, t1: origin + end, text: text, isFinal: final, source: source, words: words)]
      default: return []
      }
    }
  }
}
