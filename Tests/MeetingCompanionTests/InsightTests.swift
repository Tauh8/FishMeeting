import Foundation
import Synchronization
import Testing
@_spi(Replay) @testable import FishMeetingCore

private func workFolder() -> URL {
  FileManager.default.temporaryDirectory.appending(path: "FishTest-" + UUID().uuidString)
}

private final class TestAgent: LLMClient {
  let configuration = LLMClientConfiguration(baseURL: URL(string: "https://example.invalid")!,
                                             apiKey: "test", model: "fixture")
  let requests = Mutex<[LLMRequest]>([])
  let reply: @Sendable (Int, LLMRequest) throws -> String
  var supportsWebSearch: Bool { false }
  init(_ reply: @escaping @Sendable (Int, LLMRequest) throws -> String) { self.reply = reply }
  func complete(_ request: LLMRequest) async throws -> LLMResponse {
    let count = requests.withLock { $0.append(request); return $0.count }
    return .init(text: try reply(count, request))
  }
}

@Test @MainActor func liveTagCorrectionsAndProjectVocabulary() async throws {
  let root = workFolder(), store = MeetingStore(rootDirectory: root)
  defer { try? FileManager.default.removeItem(at: root) }
  let paths = try store.createMeeting(title: "课", language: .auto, providers: [], project: "A").paths
  let model = TestAgent { number, _ in
    let tags = number == 1 ? #"[{"name":"考试范围","reason":"老师明确说明考试章节"}]"# : "[]"
    return """
      {"blocks":[{"title":"复习","timeRange":"00:00:00–00:00:16","bullets":[
      {"text":"先看第三章","insight":{"section":"范围","tags":\(tags)}}],
      "sourceRefs":[{"bulletIndex":0,"segmentIndexes":[0]}]}],"coveredUntil":\(number * 8)}
      """
  }
  let feed = LiveSummaryFeed(clientResolver: { model }, meetingStore: store,
    dictionaryStore: DictionaryStore(fileURL: root.appending(path: "dict")),
    postMeetingTasks: PostMeetingTaskCoordinator(meetingStore: store))
  try feed.beginReplay(meetingDirectory: paths.directory)
  defer { feed.abandon() }
  let first = TranscriptSegment(t0: 1, t1: 8, text: "考试先看第三章", isFinal: true, source: .others)
  feed.ingest([first])
  _ = try await feed.replayStep(slow: true)
  let bullet = try #require(feed.topics.first?.bullets.first)
  #expect(bullet.insight?.tags?.first?.name == "考试范围")
  #expect(bullet.sourceRef?.transcriptAnchor == 1)
  var context = InsightContext.load(paths.directory)
  context.edits.overrides[bullet.id.uuidString] = [InsightTag("期末复习")]
  try context.save()
  feed.ingest([first, .init(t0: 12, t1: 16, text: "第三章只供参考", isFinal: true, source: .others)])
  _ = try await feed.replayStep(slow: true)
  let updated = try #require(feed.topics.first?.bullets.first)
  #expect(updated.id == bullet.id && updated.insight?.tags == [])
  #expect(context.tags(InsightPoint(updated)).first?.name == "期末复习")
  #expect(model.requests.withLock { $0.last?.systemPrompt.contains("期末复习") } == true)
  let other = try store.createMeeting(title: "课2", language: .auto, providers: [], project: "a").paths
  let unrelated = try store.createMeeting(title: "课3", language: .auto, providers: [], project: "B").paths
  #expect(InsightContext.forModel(other).common.contains("期末复习"))
  #expect(!InsightContext.forModel(unrelated).common.contains("期末复习"))
}

@Test func tagNormalizationRequiresGroundingAndRespectsPreferences() throws {
  var rules = TagRules()
  rules.merge("上线风险", into: "交付风险")
  rules.blocked.insert("重点")
  let detail = MeetingInsight(tags: ["上线风险", "交付风险", "重点", "延期", "其他"].map {
    .init($0, reason: "有原话")
  } + [.init("无依据")], slide: "../no", caption: "伪造")
  let value = detail.validated(evidence: true, slides: [], rules: rules)
  #expect(value.tags?.map(\.name) == ["交付风险", "延期"])
  #expect(value.slide == nil && value.caption == nil)
  #expect(detail.validated(evidence: false, slides: [], rules: rules).tags == [])
  let legacy = try JSONDecoder().decode(AnchoredText.self, from: Data(#"{"text":"旧会议"}"#.utf8))
  #expect(legacy.insight == nil)
}

@Test func separateVisionFeedsGroundedMinutesAndOfflineHTML() async throws {
  let root = workFolder(), store = MeetingStore(rootDirectory: root)
  defer { try? FileManager.default.removeItem(at: root) }
  let meeting = try store.createMeeting(title: "演示", language: .auto, providers: [])
  let paths = meeting.paths
  _ = try store.updateStatus(.completed, endedAt: .now, for: meeting)
  try "[00:00:03] 讲师：总额一百万元。".write(to: paths.transcript, atomically: true, encoding: .utf8)
  try MeetingSlides.save(slideFixture(4), at: 2.5, in: paths.directory)
  let vision = TestAgent { _, request in
    #expect(request.jpegImages.count == 1)
    #expect(!request.userPrompt.contains("讲师"))
    return "00:00:02 图中总额 100 万元"
  }
  let model = TestAgent { _, request in
    #expect(request.jpegImages.isEmpty)
    #expect(request.userPrompt.contains("图中总额"))
    #expect(request.systemPrompt.contains("优先复用"))
    return """
      {"coreConclusions":[],"decisions":[],"actionItems":[],"openQuestions":[],"keyDiscussions":[
       {"text":"预算总额","anchor":"00:00:03","insight":{"section":"预算","tags":[{"name":"预算口径","reason":"讲师说明总额"}],"slide":"00:00:02","caption":"<script>示例</script>"}},
       {"text":"无效来源","anchor":"00:59:59","insight":{"tags":[{"name":"拍板","reason":"猜测"}],"slide":"../../wrong","caption":"伪造"}}]}
      """
  }
  let pipeline = PostMeetingPipeline(minutesClient: model, meetingStore: store,
    dictionaryStore: DictionaryStore(fileURL: root.appending(path: "dict"))).resolvingVisionWith { vision }
  _ = try await pipeline.regenerateMinutes(at: paths, languages: [.chinese], includeSlides: true)
  let document = try StructuredArtifactCodec.decode(MeetingMinutesDocument.self, from: Data(contentsOf: paths.minutesStructured))
  #expect(document.keyDiscussions.first?.insight?.tags?.first?.name == "预算口径")
  #expect(document.keyDiscussions.last?.insight?.tags == [])
  #expect(document.keyDiscussions.last?.insight?.slide == nil)
  let output = root.appending(path: "out.html")
  try IllustratedMinutes.export(document: document, title: "A&B", folder: paths.directory, to: output)
  let html = try String(contentsOf: output, encoding: .utf8)
  #expect(html.contains("data:image/jpeg;base64,") && html.contains("A&amp;B"))
  #expect(!html.contains("<script>") && html.contains("&lt;script&gt;"))
  var edits = InsightEdits()
  edits.hidden.insert(2500)
  try edits.save(paths.directory)
  #expect(!MeetingSlides.hasPages(paths.directory, excluded: []))
  try IllustratedMinutes.export(document: document, title: "演示", folder: paths.directory, to: output)
  #expect(try !String(contentsOf: output, encoding: .utf8).contains("data:image/jpeg;base64,"))
}

@Test @MainActor func liveSlidesAreIncrementalAndUnsupportedVisionFallsBackToText() async throws {
  let root = workFolder(), store = MeetingStore(rootDirectory: root)
  defer { try? FileManager.default.removeItem(at: root) }
  let paths = try store.createMeeting(title: "课程", language: .auto, providers: []).paths
  try MeetingSlides.save(slideFixture(1), at: 2, in: paths.directory)
  let model = TestAgent { number, request in
    if number == 1 { throw SlideRequestError.unsupported }
    return """
      {"blocks":[{"title":"课程","timeRange":"00:00:01–00:00:09",
      "bullets":[{"text":"第\(number)段","insight":{"slide":"00:00:18","caption":"图中数据"}}],
      "sourceRefs":[{"bulletIndex":0,"segmentIndexes":[0]}]}],"coveredUntil":\(number * 8)}
      """
  }
  let feed = LiveSummaryFeed(laneClientResolver: { _ in model }, liveImagesEnabled: { true },
    meetingStore: store, dictionaryStore: DictionaryStore(fileURL: root.appending(path: "dict")),
    postMeetingTasks: PostMeetingTaskCoordinator(meetingStore: store))
  try feed.beginReplay(meetingDirectory: paths.directory)
  defer { feed.abandon() }
  var segments = [TranscriptSegment]()
  for n in 0..<3 {
    if n == 2 { try MeetingSlides.save(slideFixture(2), at: 18, in: paths.directory) }
    segments.append(.init(t0: Double(n*8+1), t1: Double(n*8+8), text: "课堂问题\(n)", isFinal: true, source: .others))
    feed.ingest(segments)
    _ = try await feed.replayStep(slow: true)
    if n == 0 { #expect(feed.slideNotice != nil) }
  }
  let requests = model.requests.withLock { $0 }
  #expect(requests.map { $0.jpegImages.count } == [1, 0, 0, 1])
  #expect(requests.last?.userPrompt.hasSuffix("00:00:18") == true)
  #expect(feed.topics.flatMap(\.bullets).compactMap { $0.insight?.slide } == ["00:00:18"])
  #expect(feed.slideNotice == nil)
}

@Test func readerChoosesImagesOnceAndSeparatesUnconfirmedConclusions() async throws {
  let root = workFolder(), store = MeetingStore(rootDirectory: root)
  defer { try? FileManager.default.removeItem(at: root) }
  let meeting = try store.createMeeting(title: "评审", language: .auto, providers: [])
  let paths = meeting.paths
  _ = try store.updateStatus(.completed, endedAt: .now, for: meeting)
  try store.publishTranscript("[00:00:03] 讲师：周五开放试用。", at: paths)
  try MeetingSlides.save(slideFixture(4), at: 2.5, in: paths.directory)
  try MeetingSlides.save(slideFixture(5), at: 5.5, in: paths.directory)
  let model = TestAgent { _, request in
    #expect(request.systemPrompt.contains("每条最多配一张"))
    return """
    {"coreConclusions":[
      {"text":"周五试用：先开放预约。","anchor":"00:00:03","insight":{"slide":"00:00:02","caption":"日程图"}},
      {"text":"周末上线","anchor":"00:00:03","evidence":"toVerify"}],
     "keyDiscussions":[
      {"text":"开放时间","anchor":"00:00:03","insight":{"slide":"00:00:02","caption":"重复图"}},
      {"text":"邀请","anchor":"00:00:03","insight":{"slide":"00:00:05","caption":"邀请流程"}}],
     "openQuestions":[],"decisions":[],"actionItems":[]}
    """
  }
  let pipeline = PostMeetingPipeline(minutesClient: model, meetingStore: store,
    dictionaryStore: DictionaryStore(fileURL: root.appending(path: "dict")))
  _ = try await pipeline.regenerateMinutes(at: paths, languages: [.chinese], includeSlides: true)
  let doc = try StructuredArtifactCodec.decode(MeetingMinutesDocument.self, from: Data(contentsOf: paths.minutesStructured))
  #expect(doc.coreConclusions.count == 1)
  #expect(doc.coreConclusions.first?.content.insight?.caption == "日程图")
  #expect(doc.keyDiscussions.compactMap { $0.insight?.slide } == ["00:00:05"])
  #expect(doc.openQuestions.map(\.content.text) == ["周末上线"])
  let html = root.appending(path: "out.html")
  try IllustratedMinutes.export(document: doc, title: "测试", folder: paths.directory, to: html)
  let body = try String(contentsOf: html, encoding: .utf8)
  #expect(body.components(separatedBy: "<figure>").count == 3)
  #expect(!body.contains("重复图"))
  let rev = try #require(MinutesHistoryWriter.readRevisions(in: paths.minutesHistory).last)
  let original = MinutesComparisonData.load(rev, paths: paths)
  #expect(original.currentSource)
  try store.publishTranscript("[00:00:03] 讲师：安排另行确认。", at: paths)
  let archived = MinutesComparisonData.load(rev, paths: paths)
  #expect(!archived.currentSource)
  #expect(archived.original?.transcript?.contains("周五开放试用") == true)
  _ = try await pipeline.regenerateMinutes(at: paths, languages: [.chinese], includeSlides: false)
  let plain = try StructuredArtifactCodec.decode(MeetingMinutesDocument.self, from: Data(contentsOf: paths.minutesStructured))
  #expect(plain.coreConclusions.first?.content.insight?.slide == nil)
  let plainSlides = plain.keyDiscussions.compactMap { $0.insight?.slide }
  #expect(plainSlides.isEmpty)
}

@Test func projectWritingPreferencesAreIndependent() throws {
  let name = UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: name))
  defer { defaults.removePersistentDomain(forName: name) }
  defaults.set("课程笔记", forKey: "FishMeeting.writingStyle")
  let style = MinutesTemplate(style: "决策简报", instructions: "先写计划")
  MinutesTemplate.set(style, project: "评审", defaults: defaults)
  #expect(MinutesTemplate.resolve(project: "评审", defaults: defaults) == style)
  #expect(MinutesTemplate.resolve(project: "课程", defaults: defaults).style == "课程笔记")
  MinutesTemplate.set(nil, project: "评审", defaults: defaults)
  #expect(MinutesTemplate.resolve(project: "评审", defaults: defaults).style == "课程笔记")
}

@Test func conclusionDiffHandlesReorderingCorrectionsAndUnrelatedChanges() {
  let fixed = AnchoredText(text: "结算方式不变")
  let anchor = TranscriptAnchor(timecode: "00:00:05")
  let old = AnchoredText(text: "周一发布", anchor: anchor)
  let new = AnchoredText(text: "周三发布", anchor: anchor)
  let changes = MinutesChange.compare([fixed, old, .init(text: "关闭预订")], [new, fixed, .init(text: "单独归档")])
  #expect(changes.count == 3)
  #expect(changes.first?.old == old && changes.first?.new == new)
  #expect(changes[1].old == nil)
  #expect(changes[2].new == nil)
  #expect(MinutesChange.compare([fixed, new], [new, fixed]).isEmpty)
}

@Test func remoteFirstPersonDoesNotAssignPersonalTasks() {
  let source = MinutesAttribution(MinutesExtractionContext(harvestTranscript:
    "[00:00:03] 说话人 1：我来记录。\n[00:00:06] 我：我会安排场地。"))
  let remote = source.resolve(.init(text: "记录", owner: "发言人 1", ownership: .me,
                                    recordedAt: .init(timecode: "00:00:03")))
  #expect(remote.owner == "说话人 1")
  #expect(remote.ownership == .other)
  let wrong = source.resolve(.init(text: "记录", owner: "我", ownership: .me,
                                   recordedAt: .init(timecode: "00:00:03")))
  #expect(wrong.owner == nil && wrong.ownership == .unknown)
  let local = source.resolve(.init(text: "场地", owner: "我", ownership: .me,
                                   recordedAt: .init(timecode: "00:00:06")))
  #expect(local.owner == "我" && local.ownership == .me)
  let unknown = source.resolve(.init(text: "记录", owner: "发言人 99", ownership: .me))
  #expect(unknown.owner == nil && unknown.ownership == .unknown)
  let fake = source.resolve(.init(text: "检查", owner: "不存在的名字", ownership: .other))
  #expect(fake.owner == nil && fake.ownership == .unknown)
}
