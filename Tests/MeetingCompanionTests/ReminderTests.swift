import AVFAudio
import Foundation
import Synchronization
import Testing
@testable import FishMeetingCore

private final class MentionSocket: DoubaoSocket {
  let replies = AsyncStream.makeStream(of: String.self)
  let appended = Mutex(false)

  func send(_ text: String) async throws {
    let body = try JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any]
    switch body?["type"] as? String {
    case "session.create":
      replies.continuation.yield(#"{"type":"session.created"}"#)
    case "input_audio_buffer.append":
      let first = appended.withLock { value in defer { value = true }; return !value }
      if first {
        replies.continuation.yield(#"{"type":"input_audio_buffer.speech_started","item_id":"turn","audio_start_ms":0}"#)
        replies.continuation.yield(#"{"type":"conversation.item.input_audio_transcription.partial","item_id":"turn","partial_transcript":"小夏，请你"}"#)
      }
    case "session.close":
      replies.continuation.yield(#"{"type":"conversation.item.input_audio_transcription.completed","item_id":"turn","transcript":"小夏，请你介绍一下进度。"}"#)
      replies.continuation.yield(#"{"type":"session.closed"}"#)
    default: Issue.record("Unexpected command")
    }
  }

  func receive() async throws -> URLSessionWebSocketTask.Message {
    for await value in replies.stream { return .string(value) }
    throw CancellationError()
  }

  func cancel() { replies.continuation.finish() }
}

@MainActor
private func newAlerts() throws -> (NameAlertPreferencesStore, NameAlertSession) {
  let key = UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: key))
  let prefs = NameAlertPreferencesStore(defaults: defaults)
  prefs.setAliases(["林夏", "小夏"])
  prefs.setRemindersEnabled(true)
  defaults.removePersistentDomain(forName: key)
  let session = NameAlertSession(preferences: prefs)
  session.recordingPhaseDidChange(.recording)
  return (prefs, session)
}

@Test @MainActor func doubaoDetectsOnlyRemoteMentionsAndKeepsTranscript() async throws {
  let engine = try DoubaoRealtimeEngine(apiKey: "test", connect: { _ in MentionSocket() })
  let stream = engine.decodeObservations
  let (_, alerts) = try newAlerts()
  try await engine.start(language: .auto)
  let format = try #require(AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16000,
                                        channels: 1, interleaved: false))
  let buffer = try #require(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 2560))
  buffer.frameLength = 2560
  buffer.int16ChannelData![0].update(repeating: 250, count: 2560)
  #expect(engine.inputAudioEnd(for: .others) == nil)
  try engine.feed(buffer, source: .others, at: 12)
  try engine.feed(buffer, source: .me, at: 20)
  #expect(engine.inputAudioEnd(for: .others) == 12.16)
  #expect(engine.inputAudioEnd(for: .me) == 20.16)
  await engine.stop()

  var segments: [TranscriptSegment] = []
  for await item in stream {
    let segment = try #require(item.emittedSegment)
    #expect(item.source == segment.source)
    #expect(item.decodedRange == segment.t0...segment.t1)
    segments.append(segment)
    alerts.receive(item)
    await alerts.waitForPendingDetection()
    if item.source == .others && item.kind == .partial {
      let alert = try #require(alerts.pendingEvent)
      #expect(alert.aliasText == "小夏")
      alerts.acknowledge(eventID: alert.id)
    }
    #expect(alerts.pendingEvent == nil)
  }
  #expect(alerts.diagnostics.eventsCreated == 1)
  #expect(segments.count == 4)
  #expect(segments.filter(\.isFinal).count == 2)
  for await _ in engine.results { Issue.record("Live session buffered a duplicate transcript") }
}

@Test @MainActor func pausedNameReminderDoesNotReplayWhenResumed() async throws {
  let (prefs, alerts) = try newAlerts()
  func classroom(_ start: Double) -> LiveDecodeObservation {
    .init(source: .others, kind: .final, decodedRange: start...(start + 2),
          text: "林夏，请回答这道题。", emittedSegment: nil)
  }
  prefs.setRemindersEnabled(false)
  alerts.receive(classroom(0))
  prefs.setRemindersEnabled(true)
  await alerts.waitForPendingDetection()
  #expect(alerts.pendingEvent == nil)
  alerts.receive(classroom(5))
  await alerts.waitForPendingDetection()
  #expect(alerts.pendingEvent?.aliasText == "林夏")
}

private struct MeetingLookup: RunningAppLookup {
  let app = RunningAppInfo(pid: 333, bundleID: "com.tencent.meeting", localizedName: "腾讯会议", isRegular: true)
  func app(pid: Int32) -> RunningAppInfo? { pid == app.pid ? app : nil }
  func app(bundleID: String) -> RunningAppInfo? { bundleID == app.bundleID ? app : nil }
  func regularApp(named name: String) -> RunningAppInfo? { name == app.localizedName ? app : nil }
  func parentPID(of pid: Int32) -> Int32? { nil }
}

@Test func tencentPromptTracksCallsNotIdleAppLaunch() {
  let lookup = MeetingLookup()
  var detector = MeetingCallDetector(resolver: MeetingAppIdentityResolver(lookup: lookup, selfPID: 888))
  let now = Date()
  var app = AudioProcessSample(pid: lookup.app.pid, bundleID: "com.tencent.meeting",
                               isRunningInput: false, isRunningOutput: false)
  _ = detector.ingest([app], at: now)
  app.isRunningOutput = true
  _ = detector.ingest([app], at: now.addingTimeInterval(10))
  #expect(detector.promptCandidates.isEmpty)
  app.isRunningInput = true
  _ = detector.ingest([app], at: now.addingTimeInterval(15))
  _ = detector.ingest([app], at: now.addingTimeInterval(19))
  #expect(detector.promptCandidates.isEmpty)
  _ = detector.ingest([app], at: now.addingTimeInterval(20))
  #expect(detector.promptCandidates.first?.app.displayName == "腾讯会议")
  detector.recordingDidStart(tracking: lookup.app.bundleID)
  #expect(detector.promptCandidates.isEmpty)
  _ = detector.ingest([], at: now.addingTimeInterval(30))
  let end = detector.ingest([], at: now.addingTimeInterval(33))
  #expect(end.contains { if case .stopPromptDue = $0 { true } else { false } })
}
