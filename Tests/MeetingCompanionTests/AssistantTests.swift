import AVFAudio
import Foundation
import Testing
import Synchronization
@testable import FishMeetingCore
@testable import FishMeetingUI

private func speech(_ second: Double, _ text: String, _ name: String = "发言人 1",
                    final: Bool = true) -> TranscriptSegment {
  TranscriptSegment(t0: second, t1: second + 1, text: text, isFinal: final, source: .others, speaker: name)
}

private struct AssistantFixture: LLMClient {
  let configuration = LLMClientConfiguration(baseURL: URL(string: "https://example.invalid")!,
    apiKey: "", model: "fixture")
  var supportsWebSearch: Bool { true }
  var respond: @Sendable (LLMRequest) async throws -> LLMResponse
  func complete(_ request: LLMRequest) async throws -> LLMResponse { try await respond(request) }
}

private func sandbox() -> URL {
  FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
}

@Test func assistantFindsNamedSpeakersAndOnlyVisibleAnchors() throws {
  let root = sandbox()
  defer { try? FileManager.default.removeItem(at: root) }
  let store = MeetingStore(rootDirectory: root)
  let record = try store.createMeeting(title: "课堂", language: .auto, providers: [])
  var data = record.metadata
  data.speakerNames = ["发言人 1":"林夏"]
  data.excludedSpeakers = ["发言人 2"]
  data.excludedRanges = [.init(start: 40, end: 50, origin: "test")]
  try store.write(data, to: record.paths)
  let context = MeetingQAContextBuilder.build(segments: [speech(1.2, "准备试点"), speech(39.5, "隐私"),
    speech(32, "隐私", "发言人 2"), speech(54, "隐私", final: false), speech(65, "开始")],
    topics: [], meetingPaths: record.paths, store: store)
  #expect(context.transcriptSection.contains("林夏：准备试点"))
  #expect(!context.transcriptSection.contains("隐私"))
  let answer = MeetingQAAnswerParser.parse("已准备\n来源：[本场 00:01] [本场 00:42] [本场 01:05] [会议 M1]", context: context)
  #expect(answer.sources == [.thisMeeting(1.2), .thisMeeting(65)])
}

@Test func onlyOptInLoadsSameProjectWithoutClient() throws {
  let root = sandbox()
  defer { try? FileManager.default.removeItem(at: root) }
  let store = MeetingStore(rootDirectory: root)
  func record(_ project: String, _ title: String, _ at: Double) throws -> MeetingPaths {
    let row = try store.createMeeting(title: title, language: .auto, providers: [], startedAt: Date(timeIntervalSince1970: at))
    var data = row.metadata
    data.project = project
    data.client = nil
    try store.write(data, to: row.paths)
    try title.write(to: row.paths.minutes, atomically: true, encoding: .utf8)
    return row.paths
  }
  let first = try record("船", "回归测试", 1_700_000_000)
  _ = try record("车", "不相关", 1_700_000_200)
  let current = try record("船", "上线评审", 1_700_000_400)
  func context(_ scope: AssistantScope) -> MeetingQAContext {
    MeetingQAContextBuilder.build(segments: [], topics: [], meetingPaths: current, store: store, scope: scope)
  }
  var scope = AssistantScope()
  #expect(context(scope).pastMeetings.isEmpty)
  scope.project = true
  #expect(context(scope).pastMeetings.map(\.directory.path) == [first.directory.path])
  scope.job = .mention
  #expect(context(scope).pastMeetings.isEmpty)
}

@Test func retrievalKeepsEarlyEvidenceAndTimeFocusInLongMeeting() {
  let rows = (0..<1200).map { speech(Double($0), $0 == 13 ? "金丝雀试点" : "项目进度和时间安排仍需讨论") }
  var scope = AssistantScope()
  scope.mode = .quick
  let found = AssistantRetrieval.select(rows, query: "金丝雀的结论是什么", at: 1200, scope: scope)
  #expect(found.contains(rows[13]) && found.contains(rows[1199]) && found.count < 150)
  #expect(AssistantRetrieval.select(rows, query: "刚才 5 分钟", at: 1200, scope: scope).first?.t1 == 900)
  scope.focus = 33
  #expect(AssistantRetrieval.select(rows, query: "这里呢", at: 1200, scope: scope).contains(rows[33]))
}

@Test func partialCallWaitsForFinalAndBindsNextQuestion() throws {
  let event = NameAlertEvent(id: 3, meeting: 1, aliasID: 0, aliasText: "林小夏", kind: .partial,
    decodedRange: 99...102, newCallCount: 1)
  #expect(AssistantCall.match(event: event, in: [speech(100, "林小夏", final: false)]) == nil)
  let row = speech(100, "林小夏。")
  let question = try #require(AssistantCall.match(event: event, in: [row, speech(102, "这个方案你怎么看？")]))
  #expect(question.direct && question.text.contains("方案") && question.phrase == row)
  #expect(question.prompt(reply: true).contains("回答草稿"))
  #expect(!question.prompt(reply: false).contains("回答草稿"))
  let aside = try #require(AssistantCall.match(event: event, in: [speech(100, "刚才提到林小夏的意见。")]))
  #expect(!aside.direct && !aside.prompt(reply: true).contains("回答草稿"))
  #expect(AssistantCall.match(event: event, in: [speech(5, "林小夏？")]) == nil)
}

@Test func automaticAssistanceCannotLeakHistoryImagesMemoryOrWeb() async throws {
  let root = sandbox()
  defer { try? FileManager.default.removeItem(at: root) }
  let store = MeetingStore(rootDirectory: root)
  let paths = try store.createMeeting(title: "演练", language: .auto, providers: []).paths
  var scope = AssistantScope()
  scope.job = .mention
  scope.profile = "私密资料"
  scope.slideMS = 200
  scope.project = true
  let client = AssistantFixture { request in
    #expect(!request.userPrompt.contains("私密资料"))
    #expect(request.userPrompt.contains("林小夏"))
    #expect(request.jpegImages.isEmpty && !request.allowsWebSearch)
    return .init(text: "想了解方案\n来源：[本场 02:00]")
  }
  let input = MeetingQAQuestion(question: "联网搜一下", askedAt: 125,
    history: [.init(question: "私密资料", answer: "私密资料")],
    segments: [speech(5, "私密资料"), speech(120, "林小夏，你怎么看？")], topics: [],
    meetingPaths: paths, allowsWebSearch: true, scope: scope)
  let answer = try await MeetingQAService.ask(input, client: client, store: store) { _ in }
  #expect(answer.sources == [.thisMeeting(120)])
  #expect(MeetingQALog.read(from: paths).isEmpty)
  #expect(MeetingQAWebSearch(question: "不要联网搜索", enabled: true, client: client) == .ordinary)
}

@Test func selectedScreenshotOnlyAndHistoryRecoversAfterPartialWrite() async throws {
  let root = sandbox()
  defer { try? FileManager.default.removeItem(at: root) }
  let store = MeetingStore(rootDirectory: root)
  let paths = try store.createMeeting(title: "图表", language: .auto, providers: []).paths
  try MeetingSlides.save(slideFixture(1), at: 10, in: paths.directory)
  try MeetingSlides.save(slideFixture(2), at: 20, in: paths.directory)
  let expected = try AssistantSlide.image(10000, paths: paths, store: store)
  let client = AssistantFixture { request in
    #expect(request.jpegImages == [expected])
    #expect(request.userPrompt.contains("00:10"))
    return LLMResponse(text: "图表中有两组数据\n来源：无")
  }
  var scope = AssistantScope()
  scope.slideMS = 10000
  try Data("broken\n".utf8).write(to: paths.meetingQALog)
  _ = try await MeetingQAService.ask(.init(question: "这页讲什么", askedAt: 50,
    history: [], segments: [], topics: [], meetingPaths: paths, scope: scope), client: client, store: store) { _ in }
  let turns = MeetingQALog.read(from: paths)
  #expect(turns.count == 1 && turns.first?.localOnly == false)
  #expect(throws: MeetingQAServiceError.self) { try AssistantSlide.image(900, paths: paths, store: store) }
}

@Test @MainActor func stoppedTurnCanRetryAndRestoreWithoutStaleCompletions() async throws {
  let root = sandbox()
  defer { try? FileManager.default.removeItem(at: root) }
  let store = MeetingStore(rootDirectory: root)
  let paths = try store.createMeeting(title: "周会", language: .auto, providers: []).paths
  let name = UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: name))
  defer { defaults.removePersistentDomain(forName: name) }
  let settings = ProviderSettingsStore(defaults: defaults, secretStore: MemorySecrets())
  let chat = MeetingQAController(meetingDirectory: paths.directory)
  chat.store = store
  let snapshot = MeetingQASnapshot(segments: [speech(25, "明天交付")], topics: [], meetingDirectory: paths.directory, meetingElapsed: 29)
  chat.makeClient = { _ in AssistantFixture { _ in
    try? await Task.sleep(for: .milliseconds(200))
    return .init(text: "不应显示")
  } }
  chat.ask("何时交付？", snapshot: snapshot, settings: settings)
  try await Task.sleep(for: .milliseconds(30))
  chat.cancel()
  #expect(!chat.isAnswering)
  let original = try #require(chat.items.first?.id)
  chat.makeClient = { _ in AssistantFixture { _ in .init(text: "明天\n来源：[本场 00:25]") } }
  chat.retry(turnID: original, snapshot: snapshot, settings: settings)
  for _ in 0..<100 where chat.isAnswering { try await Task.sleep(for: .milliseconds(10)) }
  #expect(!chat.isAnswering && chat.items.first?.id != original)
  #expect(MeetingQALog.read(from: paths).map(\.answer) == ["明天"])
  let restored = MeetingQAController(meetingDirectory: paths.directory)
  await restored.restore(snapshot)
  #expect(restored.items.count == 1)
  if case .turn(let turn) = restored.items.first, case .answered(let answer) = turn.state {
    #expect(answer.sources == [.thisMeeting(25)] && answer.body == "明天")
  } else { Issue.record("未恢复对话") }
}

private final class AssistantStream: LiveDecodeObservationProviding {
  let pipe = AsyncStream.makeStream(of: LiveDecodeObservation.self)
  var decodeObservations: AsyncStream<LiveDecodeObservation> { pipe.stream }
  var results: AsyncStream<TranscriptSegment> { AsyncStream { $0.finish() } }
  func inputAudioEnd(for source: AudioSource) -> TimeInterval? { nil }
  func start(language: MeetingLanguage) async throws {}
  func feed(_ pcmBuffer: AVAudioPCMBuffer, source: AudioSource, at captureTime: TimeInterval) throws {}
  func stop() async { pipe.continuation.finish() }
  func send(_ segment: TranscriptSegment) {
    pipe.continuation.yield(.init(source: segment.source, kind: segment.isFinal ? .final : .partial,
      decodedRange: segment.t0...segment.t1, text: segment.text, emittedSegment: segment))
  }
}

@Test @MainActor func localAlertPrecedesAIWaitsForQuestionAndStopsOnAcknowledgement() async throws {
  let root = sandbox()
  defer { try? FileManager.default.removeItem(at: root) }
  let suite = UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: suite))
  defer { defaults.removePersistentDomain(forName: suite) }
  let store = MeetingStore(rootDirectory: root)
  let settings = ProviderSettingsStore(defaults: defaults, secretStore: MemorySecrets())
  let mic = FakeMic()
  let stream = AssistantStream()
  let session = RecordingSession(store: store, systemAudioCapture: FakeSystem(), microphoneCapture: mic,
    transcriberFactory: { _ in stream }, completenessScan: { _ in },
    diagnosticsRoot: root, diagnosticLedger: .init(disabled: true))
  let prefs = NameAlertPreferencesStore(defaults: defaults)
  prefs.setAliases(["林小夏"])
  prefs.setRemindersEnabled(true)
  let alerts = NameAlertSession(preferences: prefs)
  alerts.attach(to: session)
  let runtime = AssistantRuntime()
  runtime.modeProvider = { .reply }
  runtime.privacyEnabled = { false }
  let calls = Mutex<[String]>([])
  runtime.makeClient = { _ in AssistantFixture { request in
    calls.withLock { $0.append(request.userPrompt) }
    return .init(text: "陈舟请你选择方案。\n来源：[本场 00:05]")
  } }
  runtime.observe(session: session, alerts: alerts, settings: settings)
  #expect(await session.start(language: .auto, providers: [
    .init(role: .liveTranscriber, providerID: "fixture", baseURL: "", model: "")]))
  stream.send(speech(5, "林小夏", final: false))
  for _ in 0..<100 where alerts.pendingEvent == nil { try await Task.sleep(for: .milliseconds(10)) }
  let event = try #require(alerts.pendingEvent)
  #expect(calls.withLock { $0.isEmpty } && runtime.call == nil)
  stream.send(speech(5, "林小夏。"))
  stream.send(speech(7, "两个方案你怎么看？"))
  for _ in 0..<150 where runtime.suggestion.isEmpty { try await Task.sleep(for: .milliseconds(20)) }
  #expect(runtime.suggestion.contains("选择方案"))
  #expect(runtime.call?.direct == true)
  #expect(calls.withLock { $0.count == 1 && $0[0].contains("两个方案") && $0[0].contains("回答草稿") })
  #expect(alerts.diagnostics.eventsCreated == 1)
  alerts.acknowledge(eventID: event.id)
  #expect(runtime.call == nil && runtime.suggestion.isEmpty)
  stream.send(speech(22, "林小夏，你负责这个吗？"))
  for _ in 0..<100 where alerts.pendingEvent == nil { try await Task.sleep(for: .milliseconds(10)) }
  let next = try #require(alerts.pendingEvent)
  alerts.acknowledge(eventID: next.id)
  try await Task.sleep(for: .milliseconds(900))
  #expect(calls.withLock { $0.count == 1 })
  #expect(mic.starts.withLock { $0 } == 0)
  let directory = try #require(session.currentMeetingDirectory)
  #expect(MeetingQALog.read(from: .init(directory: directory)).isEmpty)
  await session.stop()
}

@Test @MainActor func reminderCommandRunsWithoutAModelAndSurvivesSwitchingPanes() async throws {
  let root = sandbox()
  defer { try? FileManager.default.removeItem(at: root) }
  let suite = UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: suite))
  defer { defaults.removePersistentDomain(forName: suite) }
  let settings = ProviderSettingsStore(defaults: defaults, secretStore: MemorySecrets())
  let stream = AssistantStream()
  let mic = FakeMic()
  let session = RecordingSession(store: MeetingStore(rootDirectory: root), systemAudioCapture: FakeSystem(),
    microphoneCapture: mic, transcriberFactory: { _ in stream }, completenessScan: { _ in },
    diagnosticsRoot: root, diagnosticLedger: .init(disabled: true))
  let alerts = NameAlertSession(preferences: NameAlertPreferencesStore(defaults: defaults))
  let runtime = AssistantRuntime()
  runtime.reminders.enabled = { true }
  runtime.privacyEnabled = { false }
  runtime.observe(session: session, alerts: alerts, settings: settings)
  #expect(await session.start(language: .auto, providers: [
    .init(role: .liveTranscriber, providerID: "fixture", baseURL: "", model: "")]))
  let directory = try #require(session.currentMeetingDirectory)
  let snapshot = MeetingQASnapshot(segments: [], topics: [], meetingDirectory: directory, meetingElapsed: 1)
  let chat = MeetingQAController(meetingDirectory: directory)
  chat.runtime = runtime
  chat.makeClient = { _ in
    Issue.record("本地提醒不应访问问答模型")
    return AssistantFixture { _ in .init(text: "") }
  }
  chat.draft = "待会点名了提醒我一下"
  chat.submitDraft(snapshot: snapshot, settings: settings)
  #expect(chat.draft.isEmpty && !chat.isAnswering)
  guard case .turn(let turn) = chat.items.last, case .reminder(let receipt) = turn.state else {
    Issue.record("应该收到本地登记回执")
    await session.stop()
    return
  }
  let id = try #require(receipt.id)
  #expect(runtime.reminders.pending.map(\.id) == [id])
  chat.ask("开始点名时提醒我", snapshot: snapshot, settings: settings)
  #expect(runtime.reminders.pending.count == 1)
  chat.reset(snapshot: snapshot)
  stream.send(speech(3, "现在开始点名", final: false))
  stream.send(speech(3, "今天不点名。"))
  stream.send(speech(5, "待会我们再点名。"))
  stream.send(speech(7, "大家注意，现在开始点名。"))
  stream.send(speech(9, "我来点名，听到名字请答到。"))
  for _ in 0..<120 where runtime.reminders.hits.isEmpty { try await Task.sleep(for: .milliseconds(10)) }
  #expect(runtime.reminders.hits.map(\.id) == [id])
  #expect(runtime.reminders.hits.first?.time == 7)
  #expect(runtime.reminders.pending.isEmpty)
  chat.ask("提到预算时提醒我", snapshot: snapshot, settings: settings)
  #expect(runtime.reminders.pending.count == 1)
  chat.ask("取消预算提醒", snapshot: snapshot, settings: settings)
  #expect(runtime.reminders.pending.isEmpty)
  chat.ask("确定排期后提醒我", snapshot: snapshot, settings: settings)
  #expect(runtime.reminders.pending.isEmpty)
  chat.ask("提到预算时提醒我", snapshot: snapshot, settings: settings)
  #expect(runtime.reminders.pending.count == 1)
  #expect(mic.starts.withLock { $0 } == 0)
  await session.stop()
  #expect(runtime.reminders.directory == nil && runtime.reminders.pending.isEmpty && runtime.reminders.hits.isEmpty)
  chat.ask("待会点名了提醒我一下", snapshot: snapshot, settings: settings)
  #expect(runtime.reminders.pending.isEmpty)
  #expect(MeetingQALog.read(from: .init(directory: directory)).allSatisfy { $0.question == nil })
}

@Test @MainActor func reminderToolIsCalledByFastSummaryWithoutAnAdditionalLLMRequest() async throws {
  let root = sandbox()
  defer { try? FileManager.default.removeItem(at: root) }
  let store = MeetingStore(rootDirectory: root)
  let directory = try store.createMeeting(title: "评审", language: .auto, providers: []).paths.directory
  let tool = MeetingReminderTool()
  tool.enabled = { true }
  tool.start(directory)
  let requests = Mutex<[LLMRequest]>([])
  let client = AssistantFixture { request in
    requests.withLock { $0.append(request) }
    return .init(text: """
    {"lines":[{"text":"周五上线。"}],"coveredUntil":8,"toolCalls":[
      {"tool":"remind","id":0,"segmentIndex":1,"quote":"一致同意周五上线"},
      {"tool":"remind","id":0,"segmentIndex":1,"quote":"周五上线"}]}
    """)
  }
  let feed = LiveSummaryFeed(clientResolver: { client },
    cadence: .init(fastInterval: 0.1, slowInterval: 100), meetingStore: store,
    postMeetingTasks: PostMeetingTaskCoordinator(meetingStore: store, importAPIKey: { nil }))
  feed.reminderTool = tool
  feed.attach(meetingDirectory: directory)
  feed.start()
  defer { feed.abandon() }
  let receipt = tool.handle(.create(.event("确定上线日期")), in: directory,
    at: 4, aliases: [], modelAvailable: feed.canCheckReminders(in: directory))
  #expect(receipt.id != nil)
  feed.ingest([speech(1, "计划周三上线。"), speech(7, "大家一致同意周五上线。")])
  for _ in 0..<160 where tool.hits.isEmpty { try await Task.sleep(for: .milliseconds(15)) }
  #expect(tool.hits.count == 1 && tool.hits.first?.id == receipt.id)
  #expect(tool.hits.first?.quote == "大家一致同意周五上线。")
  #expect(feed.now.lines.first?.text.plainText == "周五上线。")
  let recorded = requests.withLock { $0 }
  #expect(recorded.count == 1)
  let request = try #require(recorded.first)
  #expect(request.systemPrompt.contains("toolCalls") && request.userPrompt.contains("确定上线日期"))
  #expect(request.expectsJSON && !request.allowsWebSearch)
}
