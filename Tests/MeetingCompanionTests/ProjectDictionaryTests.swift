import Foundation
import Synchronization
import Testing
@testable import FishMeetingCore
@testable import FishMeetingUI

private struct VocabularyFixture {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  var store: DictionaryStore { DictionaryStore(fileURL: root.appendingPathComponent("词典.txt")) }
  var ignores: HarvestIgnoreStore { HarvestIgnoreStore(fileURL: root.appendingPathComponent("ignored.json")) }
  var meetings: MeetingStore { MeetingStore(rootDirectory: root.appendingPathComponent("meetings")) }
  func clean() { try? FileManager.default.removeItem(at: root) }
}

@Test func projectTermsWinWithoutLeakingNamesOrChangingSharedFile() throws {
  let f = VocabularyFixture()
  defer { f.clean() }
  try f.store.save(["王明=小王,明哥", "通用术语", "代号=旧款"])
  let original = try Data(contentsOf: f.store.fileURL)
  try f.store.scoped(to: " Apollo ").save(["王海=小王", "代号=飞船"])
  try f.store.scoped(to: "远航").save(["王佳=小王"])
  #expect(try f.store.hotwords(for: "APOLLO") == ["王海", "小王", "代号", "飞船", "王明", "明哥", "通用术语"])
  #expect(try f.store.hotwords(for: "远航") == ["王佳", "小王", "王明", "明哥", "通用术语", "代号", "旧款"])
  #expect(try f.store.hotwords(for: nil) == f.store.hotwords(for: "未标注"))
  #expect(try f.store.hotwords(for: " ") == ["王明", "小王", "明哥", "通用术语", "代号", "旧款"])
  #expect(try Data(contentsOf: f.store.fileURL) == original)
  let clause = try #require(PostMeetingPipeline.chineseGlossaryClause(entries: f.store.loadEntries(for: "Apollo")))
  #expect(clause.contains("王海") && clause.contains("通用术语"))
  #expect(!clause.contains("王佳") && !clause.contains("旧款"))
}

@Test func projectPathsAreSafeAndBatchMovesRespectConflictsAndSnapshots() throws {
  let f = VocabularyFixture()
  defer { f.clean() }
  let target = "../甲/乙"
  let global = ["张三=张总", "张四=小四", "李明"]
  try f.store.save(global)
  let local = f.store.scoped(to: target)
  try local.save(["老四=小四"])
  #expect(local.fileURL.standardizedFileURL.path.hasPrefix(f.root.standardizedFileURL.path + "/项目词典/"))
  #expect(f.store.savedProjects() == [target])
  #expect(throws: DictionaryStore.MoveConflict.self) {
    try f.store.move(Array(global.prefix(2)), from: nil, to: target, ifUnchanged: global)
  }
  #expect(try f.store.load() == global)
  #expect(try local.load() == ["老四=小四"])
  try f.store.move([global[0], global[2]], from: nil, to: target, ifUnchanged: global)
  #expect(try f.store.load() == [global[1]])
  #expect(try local.load() == [global[0], global[2], "老四=小四"])
  #expect(throws: DictionaryStore.Conflict.self) {
    try f.store.move([global[1]], from: nil, to: "另一项目", ifUnchanged: global)
  }
  #expect(try f.store.scoped(to: "另一项目").load().isEmpty)
  try f.store.move([global[0]], from: target, to: nil, ifUnchanged: local.load())
  #expect(try f.store.load() == [global[0], global[1]])
}

@Test func projectVocabularyReachesBothSpeechRequestFormats() throws {
  let f = VocabularyFixture()
  defer { f.clean() }
  try f.store.save(["公共术语"])
  try f.store.scoped(to: "A").save(["星河=星星"])
  try f.store.scoped(to: "B").save(["其他团队"])
  let meeting = try f.meetings.createMeeting(title: "评审会", language: .auto, providers: [], project: " A ")
  #expect(meeting.metadata.project == "A")
  let keywords = try f.store.hotwords(for: meeting.metadata.project)
  let wire = try DoubaoRealtimeProtocol.command("session.create", keywords: keywords)
  let config = try #require(try JSONSerialization.jsonObject(with: Data(wire.utf8)) as? [String: Any])
  let session = try #require(config["session"] as? [String: Any])
  let audio = try #require(session["audio"] as? [String: Any])
  let input = try #require(audio["input"] as? [String: [String: Any]])
  #expect(input["transcription"]?["keywords"] as? [String] == ["星河", "星星", "公共术语"])
  #expect(!wire.contains("其他团队"))
  let source = f.root.appendingPathComponent("sample.m4a")
  let output = f.root.appendingPathComponent("request.json")
  try Data([1, 2, 3]).write(to: source)
  try DoubaoFileRecognition.encodeBody(source, to: output, keywords: keywords)
  let body = try #require(try JSONSerialization.jsonObject(with: Data(contentsOf: output)) as? [String: Any])
  let request = try #require(body["request"] as? [String: Any])
  let context = try #require((request["corpus"] as? [String: String])?["context"])
  let terms = try JSONDecoder().decode([String: [[String: String]]].self, from: Data(context.utf8))
  #expect(terms["hotwords"]?.compactMap { $0["word"] } == ["星河", "星星", "公共术语"])
  let updated = try f.meetings.updateTags(project: "B", at: meeting.paths)
  #expect(try f.store.hotwords(for: updated.project) == ["其他团队", "公共术语"])
}

@Test func harvestTracksMeetingProjectsAndScopedIgnores() throws {
  let f = VocabularyFixture()
  defer { f.clean() }
  let doc = MeetingMinutesDocument(coreConclusions: [], keyDiscussions: [], decisions: [],
    actionItems: [], openQuestions: [], unknownProperNouns: [.init(text: "项目术语", count: 4)])
  var items: [MeetingRecord] = []
  for project in ["A", "B", "B", ""] {
    let meeting = try f.meetings.createMeeting(title: "周会", language: .auto, providers: [], project: project)
    try StructuredArtifactCodec.encode(doc).write(to: meeting.paths.minutesStructured)
    items.append(meeting)
  }
  func index() -> DictionaryProjectIndex {
    DictionaryProjectIndex.read(store: f.store, meetings: f.meetings, ignores: f.ignores, known: ["空项目"])
  }
  try f.ignores.scoped(to: "A").ignore("项目术语")
  let initial = index()
  #expect(initial["A"].harvest.ignored.count == 1)
  #expect(initial["B"].harvest.actionable.first?.meetingCount == 2)
  #expect(initial[nil].harvest.singleMeeting.count == 1)
  #expect(initial["空项目"].harvest.isEmpty && initial.totalPending == 1)
  try f.store.scoped(to: "B").save(["项目术语"])
  #expect(index()["B"].harvest.isEmpty)
  _ = try f.meetings.updateTags(project: "A", at: items[1].paths)
  #expect(index()["A"].harvest.ignored.first?.meetingCount == 2)
  try f.ignores.scoped(to: "A").removeAll(["项目术语"])
  #expect(index()["A"].harvest.actionable.count == 1)
  try f.store.save(["通用术语=项目术语"])
  #expect(index()[nil].harvest.isEmpty && index()["A"].harvest.isEmpty)
}

@Test @MainActor func dictionaryPageSwitchesScopeAndMovesWithoutRetainingSearch() async throws {
  let f = VocabularyFixture()
  defer { f.clean() }
  let suiteName = UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: suiteName))
  defer { defaults.removePersistentDomain(forName: suiteName) }
  let dir = ClientProjectDirectory(defaults: defaults)
  try f.store.save(["已有词"])
  let pane = DictionaryPaneModel(store: f.store, meetingStore: f.meetings,
                                 harvestIgnoreStore: f.ignores, projectDirectory: dir)
  func waitForReload() async throws {
    for _ in 0..<200 where pane.isLoading { try await Task.sleep(for: .milliseconds(10)) }
    try #require(!pane.isLoading)
  }
  try await waitForReload()
  pane.createProject("新产品")
  #expect(dir.projects(for: "") == ["新产品"] && pane.words.isEmpty)
  pane.query = "专有名"
  try pane.save(DictionaryDraft(name: pane.query, aliases: "短名", existing: pane.words))
  try await waitForReload()
  #expect(pane.words == ["专有名=短名"] && pane.query.isEmpty)
  pane.query = "短名"
  pane.selectProject(nil)
  #expect(pane.words == ["已有词"] && pane.query.isEmpty)
  try pane.move(["已有词"], to: "新产品")
  try await waitForReload()
  #expect(pane.words == ["已有词", "专有名=短名"])
  #expect(try f.store.load().isEmpty)
  pane.selectProject(nil)
  #expect(pane.words.isEmpty)
}

private actor VocabularyTransport: HTTPTransport {
  private(set) var submissions: [String: [String]] = [:]

  func data(for request: URLRequest) async throws -> (Data, HTTPURLResponse) {
    let body = try #require(request.httpBody)
    let object = try #require(try JSONSerialization.jsonObject(with: body) as? [String: Any])
    let audioURL = try #require((object["audio"] as? [String: Any])?["url"] as? String)
    let params = try #require(object["request"] as? [String: Any])
    let context = try #require((params["corpus"] as? [String: String])?["context"])
    let payload = try JSONDecoder().decode([String: [[String: String]]].self, from: Data(context.utf8))
    submissions[audioURL] = payload["hotwords"]?.compactMap { $0["word"] }
    let url = try #require(request.url)
    let response = try #require(HTTPURLResponse(url: url, statusCode: 200, httpVersion: nil,
                                              headerFields: ["X-Api-Status-Code": "20000000"]))
    return (Data("{}".utf8), response)
  }

  func upload(for request: URLRequest, fromFile fileURL: URL) async throws -> (Data, HTTPURLResponse) {
    throw CancellationError()
  }
  func lines(for request: URLRequest) async throws -> (AsyncThrowingStream<String, Error>, HTTPURLResponse) {
    throw CancellationError()
  }
}

@Test func simultaneousTranscriptionJobsKeepDistinctProjectHotwords() async throws {
  let f = VocabularyFixture()
  defer { f.clean() }
  try f.store.save(["通用词"])
  try f.store.scoped(to: "A").save(["张恒=张工"])
  try f.store.scoped(to: "B").save(["张鑫=张工"])
  let transport = VocabularyTransport()
  let provider: any BatchTranscriptionProvider = VolcengineBatchTranscriptionProvider(
    configuration: .init(authentication: .apiKey("test")), transport: transport, dictionaryStore: f.store,
    diagnosticsLedger: .init(disabled: true))
  let first = try #require(URL(string: "https://example.invalid/a.m4a"))
  let second = try #require(URL(string: "https://example.invalid/b.m4a"))
  async let a = provider.forProject("A").submit(audioFiles: [first], language: .auto,
                                               enableChannelSplit: false, audioFormat: "m4a")
  async let b = provider.forProject("B").submit(audioFiles: [second], language: .auto,
                                               enableChannelSplit: false, audioFormat: "m4a")
  _ = try await (a, b)
  let results = await transport.submissions
  #expect(results[first.absoluteString] == ["张恒", "张工", "通用词"])
  #expect(results[second.absoluteString] == ["张鑫", "张工", "通用词"])
}

private final class VocabularySummaryClient: LLMClient, Sendable {
  let configuration = LLMClientConfiguration(baseURL: URL(string: "https://example.invalid")!,
                                             apiKey: "", model: "test")
  var supportsWebSearch: Bool { false }
  let prompts = Mutex<[String]>([])
  func complete(_ request: LLMRequest) async throws -> LLMResponse {
    prompts.withLock { $0.append(request.systemPrompt) }
    return .init(text: #"{"lines":[{"text":"周五上线。"}],"coveredUntil":8}"#)
  }
}

@Test @MainActor func liveSummaryUsesMeetingProjectAndExcludesOtherProjectNames() async throws {
  let f = VocabularyFixture()
  defer { f.clean() }
  try f.store.save(["通用名册测试"])
  try f.store.scoped(to: "甲组").save(["星河计划", "张恒=张工"])
  try f.store.scoped(to: "乙组").save(["潮汐计划", "张鑫=张工"])
  let meetings = f.meetings
  let meeting = try meetings.createMeeting(title: "评审", language: .auto, providers: [], project: "甲组")
  let client = VocabularySummaryClient()
  let feed = LiveSummaryFeed(clientResolver: { client }, cadence: .init(fastInterval: 0.1, slowInterval: 100),
    meetingStore: meetings, dictionaryStore: f.store,
    postMeetingTasks: PostMeetingTaskCoordinator(meetingStore: meetings, importAPIKey: { nil }))
  feed.attach(meetingDirectory: meeting.paths.directory)
  feed.start()
  defer { feed.abandon() }
  feed.ingest([.init(t0: 1, t1: 2, text: "张工会在周五上线。", isFinal: true, source: .others),
               .init(t0: 7, t1: 8, text: "大家一致同意。", isFinal: true, source: .others)])
  for _ in 0..<160 where client.prompts.withLock({ $0.isEmpty }) {
    try await Task.sleep(for: .milliseconds(15))
  }
  let prompt = try #require(client.prompts.withLock { $0.first })
  #expect(prompt.contains("通用名册测试") && prompt.contains("星河计划") && prompt.contains("张恒"))
  #expect(!prompt.contains("潮汐计划") && !prompt.contains("张鑫"))
}
