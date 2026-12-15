import AVFAudio
import Foundation
import Testing
@testable import FishMeetingCore
@testable import FishMeetingUI

@Test func oldLogUsesOnlyKnownTimesAndDoesNotInferMissingCredentials() throws {
  let json = #"{"kind":"liveTranscriber","firstAt":35,"lastAt":142,"count":2}"#
  let record = try JSONDecoder().decode(InMeetingFailureRecord.self, from: Data(json.utf8))
  let start = Date(timeIntervalSinceReferenceDate: 0)
  let pause = SleepPause(meetingTime: 45, sleptAt: start + 45, resumedAt: start + 105)
  let row = MeetingLogEntry(record: record, start: start, pauses: [pause])
  #expect(row.timestamp == "00:35 – 01:22")
  #expect(row.message.contains("共 2 次"))
  #expect(row.message.contains("未记录具体原因"))
  #expect(row.link?.pane == .live)
  #expect(row.link?.title == "查看转写设置")
}

@Test func logGroupsBySourceLaneAndCauseAndOrdersOutOfSequenceDates() throws {
  let start = Date()
  var log = InMeetingFailureLog()
  log.note(.liveTranscriber, cause: "connection", at: start + 18, source: .others)
  log.note(.liveTranscriber, cause: "connection", at: start + 4, source: .me)
  log.note(.liveTranscriber, cause: "connection", at: start + 8, source: .others)
  log.note(.liveTranscriber, cause: "backlog", at: start + 10, source: .others)
  log.note(.liveSummary, cause: "missingModel", lane: .fast)
  log.note(.liveSummary, cause: "missingModel", lane: .slow)
  #expect(log.records.count == 5)
  let first = try #require(log.records.first)
  #expect(first.firstAt == start + 8 && first.lastAt == start + 18 && first.count == 2)
  #expect(first.title.contains("电脑"))
  let encoded = try JSONEncoder().encode(log.records)
  #expect(try JSONDecoder().decode([InMeetingFailureRecord].self, from: encoded) == log.records)
}

@Test func logOffersRelevantSettingsAndNeverShowsUntrustedErrorText() throws {
  func row(_ kind: InMeetingFailureRecord.Kind, _ cause: String) -> MeetingLogEntry {
    let now = Date()
    return MeetingLogEntry(record: .init(kind: kind, cause: cause, firstAt: now), start: now, pauses: [])
  }
  for code in ["missingKey", "keyAccess", "missingModel", "configuration", "rejected"] {
    #expect(row(.liveTranscriber, code).link?.pane == .live)
  }
  for code in ["connection", "backlog", "finalPhrase", "invalidResponse", "save", "startup"] {
    #expect(row(.liveTranscriber, code).link == nil)
  }
  for code in ["missingModel", "configuration"] {
    #expect(row(.liveSummary, code).link?.pane == .models)
  }
  for code in ["missingKey", "authentication", "permission"] {
    #expect(row(.liveSummary, code).link?.pane == .providers)
  }
  for code in ["offline", "persistence", "connection", "timeout", "unknown", "rateLimit"] {
    #expect(row(.liveSummary, code).link == nil)
  }
  for kind in [InMeetingFailureRecord.Kind.liveSummary, .liveTranscriber, .microphoneSilent, .systemAudio] {
    let unknown = row(kind, "untrusted-response")
    #expect(!unknown.message.contains("untrusted-response"))
    #expect(!unknown.message.contains("诊断包"))
  }
  let request = RecoverySettingsRequest(pane: .files)
  #expect(request.target == .pane(.files))
}

@Test func startupErrorsDoNotPersistProviderValuesOrModelPaths() throws {
  let error = TranscriberEngineError.missingLocalModel(
    engine: "local", directory: URL(fileURLWithPath: "/private/example"), missingFiles: ["example.bin"])
  var log = InMeetingFailureLog()
  log.noteTranscription(.atStartup(error))
  log.noteTranscription(.atStartup(ProviderRuntimeConfigurationError.missingSecret(
    .liveTranscriber, .apiKey, key: "example-account")))
  #expect(log.records.map(\.cause) == ["missingModel", "missingKey"])
  let json = String(decoding: try JSONEncoder().encode(log.records), as: UTF8.self)
  #expect(!json.contains("example"))
  #expect(LiveTranscriptionIssue.atStartup(DoubaoRealtimeProtocol.Failure.missingKey) == .missingKey)
  #expect(LiveTranscriptionIssue.atStartup(KeychainError.corrupted) == .keyAccess)
  #expect(LiveTranscriptionIssue.atStartup(URLError(.timedOut)) == .connection)
  #expect(LiveTranscriptionIssue.atStartup(CocoaError(.fileWriteOutOfSpace)) == .save)
}

private final class DeniedSocket: DoubaoSocket {
  func send(_ text: String) async throws {}
  func receive() async throws -> URLSessionWebSocketTask.Message {
    .string(#"{"type":"session.failed","message":"untrusted-response"}"#)
  }
  func cancel() {}
}

@Test func rejectedSessionKeepsTheSourceWithoutLeakingTheResponse() async throws {
  let engine = try DoubaoRealtimeEngine(apiKey: "sample", connect: { _ in DeniedSocket() })
  try await engine.start(language: .auto)
  let format = try #require(AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16000,
                                           channels: 1, interleaved: false))
  let buffer = try #require(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 3200))
  buffer.frameLength = 3200
  buffer.int16ChannelData![0].update(repeating: 450, count: 3200)
  try engine.feed(buffer, source: .others, at: 0)
  await engine.stop()
  var events: [LiveEngineEvent] = []
  for await event in engine.engineEvents { events.append(event) }
  #expect(events == [.cloudInterruption(.others, .rejected)])
}

@Test func recoveredLogShowsExactGapAndSkipsUnresolvedInterruptions() throws {
  var gap = CaptureInterruption(leg: .systemAudio, lastGoodSecondsIntoMeeting: 59)
  #expect(MeetingLogEntry(recovered: gap) == nil)
  gap.recoveredSecondsIntoMeeting = 71
  let row = try #require(MeetingLogEntry(recovered: gap))
  #expect(row.timestamp == "00:59 – 01:11")
  #expect(row.link == nil && row.message.contains("已恢复"))
}
