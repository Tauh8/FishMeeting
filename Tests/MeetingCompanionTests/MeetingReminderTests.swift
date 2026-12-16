import Foundation
import Testing
@testable import FishMeetingCore

@Test func reminderIntentSeparatesInstructionsFromQuestionsAndClockAlarms() {
  typealias Request = MeetingReminderIntent
  for text in ["待会点名了提醒我一下","等老师开始点名的时候，记得提醒我！","一会儿点名叫我一声","点名时通知我","提醒我一下，等老师点名的时候"] {
    #expect(Request.parse(text) == .create(.rollCall), "\(text)")
  }
  #expect(Request.parse("等叫到我的名字时提醒我") == .create(.myName))
  #expect(Request.parse("有人提到「预算」就提醒我") == .create(.mention("预算")))
  #expect(Request.parse("待会说到 API Key 时提醒我") == .create(.mention("API Key")))
  #expect(Request.parse("等他们确定上线日期后提醒我") == .create(.event("他们确定上线日期")))
  #expect(Request.parse("取消全部提醒") == .cancel("全部"))
  #expect(Request.parse("帮我取消点名提醒") == .cancel("点名"))
  #expect(Request.parse("有哪些提醒？") == .list)
  for text in ["提醒我一下","明天提醒我","五分钟后提醒我","下午三点提醒我开会"] {
    guard case .help = Request.parse(text) else { Issue.record("不应设为会议事件 \(text)"); continue }
  }
  for text in ["点名了吗？","点名提醒怎么开？","今天谁提醒我提交作业？","他说「开始点名时提醒我」是什么意思？","请总结上次的提醒","为什么没有提醒我？","提醒我的是哪位老师？","他刚才说要提醒我"] {
    #expect(Request.parse(text) == nil, "\(text)")
  }
}

@Test func reminderRollCallRejectsPlansAndNegation() {
  let condition = MeetingReminderIntent.Condition.rollCall
  let names = NameAlertAliasSet([])
  for text in ["同学们，下面我们开始点名。","点名了！","我先点一下名。","现在查考勤。","听到名字的同学请答到。","点到名字的同学请举手。"] {
    #expect(condition.matches(text, names: names), "\(text)")
  }
  for text in ["待会再点名。","老师今天不点名","现在先不点名","现在不用点名","先看点名表","先点名吗？","刚才已经点完名了","点名提醒如何设置","现在点名批评几个同学","下课后开始点名","十分钟后再开始点名","上次点名的时候","等会儿，开始点名。","有人说要开始点名，并不是真的。"] {
    #expect(!condition.matches(text, names: names), "\(text)")
  }
}

@Test @MainActor func reminderScopeStrictEvidenceAndCancellation() throws {
  let dir = URL(fileURLWithPath: "/tmp/"+UUID().uuidString, isDirectory: true)
  let tool = MeetingReminderTool()
  tool.start(dir)
  tool.enabled = { true }
  let intent = MeetingReminderIntent.create(.event("确定截止日期"))
  func make() -> MeetingReminderReceipt { tool.handle(intent, in: dir, at: 10, aliases: [], modelAvailable: true) }
  #expect(tool.handle(intent, in: dir.appendingPathComponent("other"), at: 10, aliases: [], modelAvailable: true).id == nil)
  #expect(tool.handle(.create(.myName), in: dir, at: 10, aliases: [], modelAvailable: true).id == nil)
  #expect(tool.handle(intent, in: dir, at: 10, aliases: [], modelAvailable: false).id == nil)
  let rows = [1.0,12.0].map { TranscriptSegment(t0: $0, t1: $0+1, text: "周一截止", isFinal: true, source: .others, speaker: "老师") }
  let first = try #require(make().id)
  #expect(make().id == first)
  #expect(tool.batch(in: dir, segments: [rows[0]]) == nil)
  let batch = try #require(tool.batch(in: dir, segments: rows))
  #expect(batch.conditions.contains(#""fromSegment":1"#))
  func apply(_ batch: MeetingReminderTool.Batch, _ json: String, _ policy: ExclusionPolicy = .none) {
    tool.apply(batch, data: Data(json.utf8), segments: rows, policy: policy)
  }
  let valid = #"{"toolCalls":[{"tool":"remind","id":0,"segmentIndex":1,"quote":"周一截止"}]}"#
  apply(batch, "{}")
  #expect(tool.modelNotice != nil)
  for invalid in [valid.replacingOccurrences(of: "remind", with: "create"),
    valid.replacingOccurrences(of: "周一截止", with: "周二截止"),
    valid.replacingOccurrences(of: ":1", with: ":0"),
    valid.replacingOccurrences(of: ":1", with: ":-1"),
    valid.replacingOccurrences(of: ":0", with: ":9")] {
    apply(batch, invalid)
  }
  apply(batch, valid, .init(excludedSpeakers: ["老师"]))
  apply(batch, valid, .init(excludedRanges: [.init(start: 12.5, end: 13, origin: "test")]))
  #expect(tool.hits.isEmpty)
  tool.cancel(first)
  let second = try #require(make().id)
  #expect(first != second)
  apply(batch, valid)
  #expect(tool.hits.isEmpty)
  let retry = try #require(tool.batch(in: dir, segments: rows))
  tool.setPaused(true, at: 11)
  #expect(tool.batch(in: dir, segments: rows) == nil)
  tool.setPaused(false, at: 11)
  apply(retry, valid)
  #expect(tool.hits.isEmpty)
  tool.isPrivate = { true }
  #expect(tool.batch(in: dir, segments: rows) == nil)
  tool.privacyChanged(at: 13)
  tool.isPrivate = { false }
  #expect(tool.batch(in: dir, segments: rows) == nil)
  tool.start(nil)
  apply(retry, valid)
  #expect(tool.hits.isEmpty && tool.pending.isEmpty)
}

@Test @MainActor func reminderLocalMatchesHonorIdentityPrivacyAndTheCurrentMeeting() async throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let store = MeetingStore(rootDirectory: root)
  let record = try store.createMeeting(title: "课堂", language: .auto, providers: [])
  let dir = record.paths.directory
  var metadata = record.metadata
  metadata.excludedSpeakers = ["保密"]
  metadata.excludedRanges = [.init(start: 20, end: 22, origin: "test")]
  try store.write(metadata, to: record.paths)
  let tool = MeetingReminderTool()
  tool.enabled = { true }
  tool.isPrivate = { true }
  tool.start(dir)
  var deliveries: [Double] = []
  tool.onHit = { deliveries.append($0.time) }
  func submit(_ condition: MeetingReminderIntent.Condition) -> UUID? {
    tool.handle(.create(condition), in: dir, at: 10, aliases: ["林小夏"], modelAvailable: true).id
  }
  func send(_ time: Double, _ text: String, _ source: AudioSource = .others, final: Bool = true) {
    tool.receive(TranscriptSegment(t0: time, t1: time+1, text: text, isFinal: final,
      source: source, speaker: time == 14 ? "1" : "2"), in: dir, speakerNames: ["1": "保密"])
  }
  #expect(submit(.event("审批通过")) == nil)
  let one = try #require(submit(.myName))
  let two = try #require(submit(.mention("预算")))
  send(3, "预算")
  send(11, "提到预算", .me)
  send(12, "预算", final: false)
  send(14, "林小夏，预算呢？")
  send(20, "林小夏，预算呢？")
  send(24, "林小夏，你在吗？")
  send(25, "预算")
  send(26, "林小夏，预算是多少？")
  for _ in 0..<120 where deliveries.count < 2 { try await Task.sleep(for: .milliseconds(10)) }
  #expect(deliveries == [24,25])
  #expect(tool.hits.map(\.id) == [one,two])
  #expect(tool.pending.isEmpty)
  _ = submit(.mention("结论"))
  send(27,"结论")
  tool.start(dir.appendingPathComponent("next"))
  try await Task.sleep(for: .milliseconds(30))
  #expect(deliveries == [24,25])
  #expect(tool.pending.isEmpty && tool.hits.isEmpty)
}

@Test @MainActor func reminderControlsDoNotCancelAmbiguousRequestsOrInvokeInactiveTools() throws {
  let dir = URL(fileURLWithPath: "/tmp/"+UUID().uuidString, isDirectory: true)
  let tool = MeetingReminderTool()
  tool.enabled = { true }
  tool.start(dir)
  func command(_ intent: MeetingReminderIntent) -> MeetingReminderReceipt {
    tool.handle(intent, in: dir, at: 0, aliases: [], modelAvailable: true)
  }
  _ = command(.create(.rollCall))
  _ = command(.create(.mention("预算")))
  #expect(command(.list).message.contains("预算"))
  _ = command(.cancel(""))
  #expect(tool.pending.count == 2)
  _ = command(.cancel("点名"))
  #expect(tool.pending.map(\.title) == ["提到「预算」"])
  for index in 0..<10 { _ = command(.create(.event("细节\(index)"))) }
  #expect(tool.pending.count == MeetingReminderTool.limit)
  _ = command(.cancel("全部"))
  #expect(tool.pending.isEmpty)
  tool.enabled = { false }
  #expect(command(.create(.rollCall)).id == nil)
  #expect(tool.pending.isEmpty)
}
