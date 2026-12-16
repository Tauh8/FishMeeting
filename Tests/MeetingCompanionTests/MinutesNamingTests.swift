import Foundation
import Synchronization
import Testing
@testable import FishMeetingCore

private struct MinutesAgentFixture: HTTPTransport {
  var title: String
  var beforeReply: @Sendable () throws -> Void
  func data(for request: URLRequest) async throws -> (Data, HTTPURLResponse) { throw CancellationError() }
  func upload(for request: URLRequest, fromFile: URL) async throws -> (Data, HTTPURLResponse) { throw CancellationError() }
  func lines(for request: URLRequest) async throws -> (AsyncThrowingStream<String, Error>, HTTPURLResponse) {
    let body = String(decoding: try #require(request.httpBody), as: UTF8.self)
    #expect(body.contains("suggestedTitle"))
    try beforeReply()
    let doc: [String: Any] = [
      "suggestedTitle": title, "coreConclusions": [["kind":"decision","text":"发布前完成回归测试。"]],
      "keyDiscussions":[], "decisions":[], "actionItems":[], "openQuestions":[]
    ]
    let content = String(decoding: try JSONSerialization.data(withJSONObject: doc), as: UTF8.self)
    let data = try JSONSerialization.data(withJSONObject: [
      "choices": [["delta": ["content": content], "index": 0, "finish_reason": "stop"] as [String: Any]]
    ])
    let endpoint = try #require(request.url)
    return (AsyncThrowingStream { stream in
      stream.yield("data: " + String(decoding: data, as: UTF8.self))
      stream.yield("")
      stream.yield("data: [DONE]")
      stream.yield("")
      stream.finish()
    }, try #require(HTTPURLResponse(url: endpoint, statusCode: 200,
                                  httpVersion: nil, headerFields: ["Content-Type": "text/event-stream"])))
  }
}

private func checkMinutesTitle(_ initial: String, suggestion: String, expected: String,
                               rename: String? = nil, language: MeetingLanguage = .chinese,
                               importName: String? = nil) async throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let store = MeetingStore(rootDirectory: root)
  let record = try store.createMeeting(title: initial, language: .auto, providers: [])
  let paths = record.paths
  _ = try store.updateStatus(.completed, endedAt: .now, for: record)
  if let importName {
    var imported = try store.read(from: paths)
    imported.title = importName
    imported.importedRecording = true
    imported.titleIsPlaceholder = true
    try store.write(imported, to: paths)
  }
  try "[00:00:03] 我：发布前要完成回归测试。".write(to: paths.transcript, atomically: true, encoding: .utf8)
  let calls = Mutex(0)
  let mock = MinutesAgentFixture(title: suggestion) {
    calls.withLock { $0 += 1 }
    if let rename { try store.renameMeeting(to: rename, at: paths) }
  }
  let client = OpenAICompatibleLLMClient(
    configuration: .init(baseURL: URL(string: "https://provider.example.com/v1")!,
                         apiKey: "fixture", model: "fixture-model"),
    transport: mock, diagnosticsLedger: .init(disabled: true))
  let pipeline = PostMeetingPipeline(minutesClient: client, meetingStore: store,
    dictionaryStore: DictionaryStore(fileURL: root.appendingPathComponent("dict.txt")))
  _ = try await pipeline.regenerateMinutes(at: paths, languages: [language], includeSlides: false)
  #expect(calls.withLock { $0 } == 1)
  #expect(try store.read(from: paths).title == expected)
  #expect(store.listMeetings().first?.metadata.title == expected)
  let url = language == .chinese ? paths.minutes : paths.minutesEnglish
  #expect(try String(contentsOf: url, encoding: .utf8).hasPrefix("# " + expected + " · "))
}

@Test func agentNamesOnlyUntitledMeetingsOnCommit() async throws {
  try await checkMinutesTitle("  ", suggestion: "发布前的回归测试安排", expected: "发布前的回归测试安排")
  try await checkMinutesTitle("例会", suggestion: "模型建议", expected: "例会")
  try await checkMinutesTitle("会议", suggestion: "模型建议", expected: "会议")
  try await checkMinutesTitle("", suggestion: "模型建议", expected: "人工改名", rename: "人工改名")
  try await checkMinutesTitle("", suggestion: "模型建议", expected: "会议", rename: "会议")
  try await checkMinutesTitle("", suggestion: "录音主题", expected: "录音主题", importName: "REC-002")
  try await checkMinutesTitle("", suggestion: "Release checks", expected: "Release checks", language: .english)
}

@Test func malformedTitleDoesNotBreakMinutesOrOverwritePlaceholder() async throws {
  for bad in ["...", "会议纪要", "无", "一行\n另一行", String(repeating: "长", count: 45)] {
    try await checkMinutesTitle("", suggestion: bad, expected: "会议")
  }
  #expect(MeetingMetadata(title: "会议", language: .auto, providers: []).acceptsMinutesTitle)
  #expect(!MeetingMetadata(title: "手动命名", language: .auto, providers: []).acceptsMinutesTitle)
}
