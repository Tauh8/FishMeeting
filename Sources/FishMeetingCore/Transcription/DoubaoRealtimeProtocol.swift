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

  static func command(_ type: String, audio: Data? = nil, options: DoubaoLiveOptions = .init(),
                      keywords: [String] = []) throws -> String {
    var body: [String: Any] = ["type": type, "event_id": UUID().uuidString]
    if type == "session.create" {
      var transcription: [String: Any] = ["model": DoubaoRealtimeEngine.model, "delay": options.delay.rawValue]
      if !keywords.isEmpty { transcription["keywords"] = Array(keywords.prefix(5000)) }
      let input: [String: Any] = [
        "format": ["type": "pcm", "rate": options.rate.rawValue],
        "transcription": transcription,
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
    let session: Session?
    let error: ServerError?
    struct Session: Decodable { let id: String? }
    struct ServerError: Decodable { let code: String? }
    struct Extra: Decodable { let segments: [TimedText]? }
    struct Usage: Decodable { let audio_duration_ms: Double? }

    // Only the event discriminator is mandatory. In particular, DDC and number
    // normalization can emit a word without a corresponding audio timestamp.
    private enum CodingKeys: String, CodingKey {
      case type, item_id, audio_start_ms, audio_end_ms, partial_transcript, transcript
      case usage, words, `extension`, session, error
    }
    init(from decoder: Decoder) throws {
      let c = try decoder.container(keyedBy: CodingKeys.self)
      type = try c.decode(String.self, forKey: .type)
      item_id = try? c.decode(String.self, forKey: .item_id)
      audio_start_ms = try? c.decode(Double.self, forKey: .audio_start_ms)
      audio_end_ms = try? c.decode(Double.self, forKey: .audio_end_ms)
      partial_transcript = try? c.decode(String.self, forKey: .partial_transcript)
      transcript = try? c.decode(String.self, forKey: .transcript)
      usage = try? c.decode(Usage.self, forKey: .usage)
      words = try? c.decode([TimedText].self, forKey: .words)
      self.extension = try? c.decode(Extra.self, forKey: .extension)
      session = try? c.decode(Session.self, forKey: .session)
      error = try? c.decode(ServerError.self, forKey: .error)
    }

    struct TimedText: Decodable {
      let text: String
      let start_ms, end_ms: Double?
      let speaker: String?
      enum CodingKeys: CodingKey { case text, start_ms, end_ms, speaker }
      init(from decoder: Decoder) {
        let c = try? decoder.container(keyedBy: CodingKeys.self)
        text = (try? c?.decode(String.self, forKey: .text)) ?? ""
        start_ms = try? c?.decode(Double.self, forKey: .start_ms)
        end_ms = try? c?.decode(Double.self, forKey: .end_ms)
        speaker = (try? c?.decode(String.self, forKey: .speaker)) ??
          (try? c?.decode(Int.self, forKey: .speaker)).map(String.init)
      }

      var range: ClosedRange<Double>? {
        guard let a = start_ms, let b = end_ms, a >= 0, b >= a, b <= 864000000 else { return nil }
        return a / 1000...b / 1000
      }
    }

    static func decode(_ message: URLSessionWebSocketTask.Message) throws -> Event {
      let event = try parse(message)
      if event.isFailure { throw Failure.rejected }
      return event
    }

    var isFailure: Bool {
      ["session.failed", "error", "conversation.item.input_audio_transcription.failed"].contains(type)
    }

    static func parse(_ message: URLSessionWebSocketTask.Message) throws -> Event {
      let data: Data
      switch message {
      case .data(let value): data = value
      case .string(let text): data = Data(text.utf8)
      @unknown default: throw Failure.invalidMessage
      }
      guard let event = try? JSONDecoder().decode(Event.self, from: data) else {
        throw Failure.invalidMessage
      }
      return event
    }
  }

  struct Timeline {
    let source: AudioSource
    let origin: TimeInterval
    let archive: LiveReplayArchive
    let options: DoubaoLiveOptions
    private var labels = LiveSpeakerResolver.Channel()
    var speakerCounts: LiveSpeakerResolver.Counts { labels.counts }
    private var starts: [String: Double] = [:]
    private var ends: [String: Double] = [:]
    private var completed: Set<String> = []
    private var previousEnd: TimeInterval = 0
    private var drafts: [String: String] = [:]
    private(set) var recoveredDraft = false
    private(set) var emptySpeech = false
    var hasPendingSpeech: Bool { !drafts.isEmpty }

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
      recoveredDraft = false
      emptySpeech = false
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
        let draft = final ? drafts.removeValue(forKey: id) : nil
        let start = max(0, starts[id] ?? previousEnd)
        let turns = event.extension?.segments ?? []
        // usage is cumulative and can include audio from the next utterance.
        let segmentEnd = turns.compactMap { $0.range?.upperBound }.max()
        let wordEnd = event.words?.compactMap { $0.range?.upperBound }.max()
        let knownEnd = ends[id] ?? segmentEnd ?? (final ? wordEnd : nil)
        let usageEnd = event.usage?.audio_duration_ms.map { $0 / 1000 }
        let end = max(start, knownEnd ?? usageEnd ?? sentSeconds)
        if final {
          completed.insert(id)
          starts[id] = nil
          ends[id] = nil
          previousEnd = max(end, previousEnd)
        }
        let base = origin
        let words = (options.wordTimestamps ? event.words : nil)?.compactMap { word -> TranscriptWord? in
          guard let range = word.range, !word.text.isEmpty else { return nil }
          return TranscriptWord(text: word.text, t0: base + range.lowerBound, t1: base + range.upperBound)
        }
        // If any speaker segment is corrupt, fall back to the complete sentence.
        // Returning just the valid segments would silently drop the remaining speech.
        if final, !turns.isEmpty, turns.allSatisfy({ turn in
          guard let r = turn.range, r.upperBound > r.lowerBound else { return false }
          return !turn.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        }) {
          var rows: [TranscriptSegment] = []
          for turn in turns {
            guard let range = turn.range else { continue }
            let t0 = origin + range.lowerBound
            let t1 = origin + range.upperBound
            var speaker: String?
            if source == .others, options.supportsSpeakers, options.text.speakers,
               let id = turn.speaker, !id.isEmpty, id != "-1" {
              speaker = archive.resolveSpeaker(id, from: t0, to: t1, channel: &labels)
            }
            let line = turn.text.split(whereSeparator: { $0.isNewline }).joined(separator: " ")
            rows.append(TranscriptSegment(t0: t0, t1: t1, text: line, isFinal: true,
              source: source, speaker: speaker, words: words?.filter { $0.t0 >= t0 && $0.t0 < t1 }))
          }
          return rows
        }
        let fallback = turns.map(\.text).joined()
        let complete = event.transcript?.trimmingCharacters(in: .whitespacesAndNewlines)
        var result = final ? (complete?.isEmpty == false ? complete : fallback) : event.partial_transcript
        // The server may send a successful, empty completion after non-empty partials.
        // Do not resurrect a single filler or carry a draft into another item/session.
        if final && result?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty != false {
          if let draft, end - start >= 1.5 {
            recoveredDraft = true
            result = draft
          } else if end - start >= 2 {
            emptySpeech = true
          }
        }
        let text = result?
          .split(whereSeparator: { $0.isNewline }).joined(separator: " ")
        guard let text = text?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty
        else { return [] }
        if !final && text.count >= 4 {
          if drafts.count >= 32, drafts[id] == nil { drafts.removeAll(keepingCapacity: true) }
          drafts[id] = text
        }
        var speaker: String?
        if recoveredDraft && source == .others && options.supportsSpeakers && options.text.speakers {
          speaker = archive.resolveSpeaker("", from: origin + start, to: origin + end,
                                           channel: &labels)
        }
        return [TranscriptSegment(
          t0: origin + start, t1: origin + end, text: text, isFinal: final, source: source,
          speaker: speaker, words: words)]
      default: return []
      }
    }
  }
}
