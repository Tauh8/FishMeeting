import Foundation

/// Fixed, content-free fields. Never include provider messages, text, audio or voice features.
struct DoubaoConnectionReport: Codable, Equatable, Sendable {
  var sessionID: String?
  var closeCode: Int?
  var networkCode: Int?
  var originMS: Int
  var sentMS = 0
  var finalizedThroughMS: Int?
  var replayMS: Int
  var speakers: LiveSpeakerResolver.Counts?
  var partials = 0
  var partialFallbacks = 0
  var emptyFinals = 0
  var finals = 0
  var missingStart = 0
  var missingEnd = 0
  var malformedTurns = 0
  var malformedMessages = 0
  var firstInvalidWordIndex: Int?
  var firstInvalidInPartial: Bool?
  var lastEvent: String?

  static func traceID(_ value: String?) -> String? {
    guard let value, (12...80).contains(value.utf8.count) else { return nil }
    if UUID(uuidString: value) != nil { return value }
    // Live sessions use a four-letter prefix and a timestamp-based log ID.
    let raw = value[...]
    let suffix = raw.dropFirst(5)
    let token = raw.prefix(4).allSatisfy({ $0.isASCII && $0.isLetter })
      && ["_", "-"].contains(String(raw.dropFirst(4).prefix(1))) ? suffix : raw
    guard (24...64).contains(token.count), token.prefix(14).allSatisfy({ $0.isASCII && $0.isNumber }),
          token.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber) }) else { return nil }
    return value
  }

  static func errorCode(_ value: String?) -> String? {
    guard let value else { return nil }
    switch value {
    case "invalid_request_error", "server_error", "invalid_parameter", "session_conflict",
         "audio_input_timeout", "session_closed", "session_expired", "model_not_found",
         "rate_limit_exceeded", "invalid_api_key", "invalid_audio_format", "invalid_audio",
         "permission_denied", "internal_error", "service_unavailable", "invalid_event",
         "invalid_request", "concurrency_limit_exceeded", "insufficient_quota": return value
    default: return "other"
    }
  }

  mutating func observe(_ event: DoubaoRealtimeProtocol.Event) {
    switch event.type {
    case "session.created": sessionID = Self.traceID(event.session?.id)
    case "conversation.item.input_audio_transcription.partial": partials += 1
    case "conversation.item.input_audio_transcription.completed": finals += 1
    case "input_audio_buffer.speech_started", "input_audio_buffer.speech_stopped",
         "input_audio_buffer.committed", "session.closed", "session.failed", "error",
         "conversation.item.input_audio_transcription.failed": break
    default: lastEvent = "other"; return
    }
    lastEvent = event.type
    for (index, word) in (event.words ?? []).enumerated() where word.range == nil {
      if firstInvalidWordIndex == nil {
        firstInvalidWordIndex = index
        firstInvalidInPartial = event.type.hasSuffix(".partial")
      }
      if word.start_ms == nil { missingStart += 1 }
      if word.end_ms == nil { missingEnd += 1 }
    }
    malformedTurns += event.extension?.segments?.filter { $0.range == nil || $0.text.isEmpty }.count ?? 0
  }
}

struct DoubaoDiagnostics: Sendable {
  let ledger: DiagnosticEventLedger
  let meetingHash: String?
  let source: AudioSource
  let correlationID = UUID().uuidString.lowercased()
  let started = Date()

  func record(_ stage: String, _ report: DoubaoConnectionReport, socket: any DoubaoSocket,
              category: String? = nil, code: String? = nil) {
    let response = (socket as? LiveDoubaoSocket)?.task.response as? HTTPURLResponse
    var fields = DiagnosticEventFields(
      family: "asr", operation: "realtime", role: "liveTranscriber", origin: source.rawValue,
      meetingHash: meetingHash, providerID: DoubaoRealtimeEngine.providerID, model: DoubaoRealtimeEngine.model,
      stage: stage, category: category, httpStatus: response?.statusCode,
      providerErrorCode: DoubaoConnectionReport.errorCode(code),
      latencyMs: Int(Date().timeIntervalSince(started) * 1000),
      providerLogID: DoubaoConnectionReport.traceID(response?.value(forHTTPHeaderField: "X-Tt-Logid")))
    var snapshot = report
    if let task = (socket as? LiveDoubaoSocket)?.task, task.closeCode != .invalid {
      snapshot.closeCode = task.closeCode.rawValue
    }
    fields.liveASR = snapshot
    ledger.append(event: "asr." + stage, severity: category == nil ? .notice : .error,
                  source: "doubao", correlationID: correlationID, fields: fields)
  }
}
