import Foundation
import Testing
import FishMeetingCore
@testable import FishMeetingUI

@Test @MainActor func dictionarySeparatesNamesAndAliasesAndKeepsLegacyFormat() {
  #expect(DictionaryEntry.parse("=") == nil)
  #expect(DictionaryEntry.parse("=小张") == nil)
  #expect(!DictionaryDraft(name: " = ", aliases: "", existing: []).canSave)
  #expect(!DictionaryDraft(name: "   ", aliases: "小张", existing: []).canSave)
  let draft = DictionaryDraft(name: " 张明 ", aliases: "张明， 小张、 张工,小张", existing: [])
  #expect(draft.lines == ["张明=小张,张工"])
  #expect(DictionarySettingsView.matches(draft.lines[0], keyword: "张工"))
  #expect(!DictionaryDraft(name: "小张", aliases: "", existing: draft.lines).canSave)
  let edit = DictionaryDraft(name: "张明", aliases: "张工", existing: draft.lines, editing: draft.lines[0])
  #expect(edit.lines == ["张明=张工"])
  #expect(!DictionaryDraft(name: "张明", aliases: "", existing: [], editing: draft.lines[0]).canSave)
}

@Test func dictionaryBatchPreviewsSkippedWordsAndBlocksInvalidLines() {
  let batch = DictionaryDraft(batch: "FM\n计划 A\n\n张明=张工，小张\n小张\n计划 a", existing: ["FishMeeting=FM"])
  #expect(batch.lines == ["计划 A", "张明=张工,小张"])
  #expect(batch.skipped == ["FM", "小张", "计划 a"])
  #expect(!DictionaryDraft(batch: "ABC\nabc", existing: ["Abc"]).canSave)
  let bad = DictionaryDraft(batch: "新词\n=张总", existing: [])
  #expect(!bad.canSave)
  #expect(bad.issue?.contains("第 2 行") == true)
}

@Test func dictionaryDoesNotOverwriteExternalChanges() throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let store = DictionaryStore(fileURL: root.appendingPathComponent("词典.txt"))
  try store.save(["原词"])
  let snapshot = try store.load()
  try store.save(["来自外部的编辑"])
  #expect(throws: DictionaryStore.Conflict.self) {
    try store.save(["新词"] + snapshot, ifUnchanged: snapshot)
  }
  #expect(try store.load() == ["来自外部的编辑"])
}

@Test @MainActor func searchAndHarvestCorrectionDoNotSaveMisrecognitions() async throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let store = DictionaryStore(fileURL: root.appendingPathComponent("词典.txt"))
  let ignores = HarvestIgnoreStore(fileURL: root.appendingPathComponent("ignored.json"))
  let model = DictionaryPaneModel(
    store: store, meetingStore: MeetingStore(rootDirectory: root), harvestIgnoreStore: ignores)
  for _ in 0..<200 where model.isLoading { try await Task.sleep(for: .milliseconds(10)) }
  model.query = "星河项目"
  #expect(model.visibleWords.isEmpty)
  #expect(try store.load().isEmpty)
  let request = DictionaryDraft(name: model.query, aliases: "", existing: model.words)
  try model.save(request)
  #expect(model.query.isEmpty)
  #expect(try store.load() == ["星河项目"])
  for _ in 0..<200 where model.isLoading { try await Task.sleep(for: .milliseconds(10)) }
  let candidate = HarvestSourceCandidate(
    text: "飞时会议", variants: ["飞石会议"], count: 4,
    anchor: nil, meeting: .init(directory: root, title: "示例", startedAt: Date()))
  let item = try #require(HarvestAggregator.aggregate(sources: [candidate], rosterForms: [], ignored: []).actionable.first)
  let draft = DictionaryDraft(name: "FishMeeting", aliases: "FM", existing: model.words)
  try model.save(draft, harvest: item)
  for _ in 0..<200 where model.isLoading { try await Task.sleep(for: .milliseconds(10)) }
  #expect(try store.load() == ["FishMeeting=FM", "星河项目"])
  let corrected = HarvestAggregator.aggregate(
    sources: [candidate], rosterForms: try store.loadEntries().flatMap(\.allSpokenForms),
    ignored: try ignores.load())
  #expect(corrected.actionable.isEmpty)
  #expect(corrected.ignored.first?.text == item.text)
  try ignores.removeAll(item.forms)
  #expect(try ignores.load().isEmpty)
}

@Test @MainActor func projectCreationPersistsAndMovingTargetsOnlyTheChosenMeeting() async throws {
  let suite = "test-fish-projects-" + UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: suite))
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer {
    defaults.removePersistentDomain(forName: suite)
    try? FileManager.default.removeItem(at: root)
  }
  let directory = ClientProjectDirectory(defaults: defaults)
  directory.createProject(" Apollo ")
  directory.createProject("apollo")
  directory.createProject(" ")
  #expect(ClientProjectDirectory(defaults: defaults).projects(for: "") == ["Apollo"])
  let store = MeetingStore(rootDirectory: root)
  let first = try store.createMeeting(title: "周会", language: .auto, providers: [])
  let second = try store.createMeeting(title: "评审", language: .auto, providers: [])
  let items = await MeetingLibrarySnapshotLoader.live.load(from: store)
  let model = MeetingLibraryModel(
    meetingStore: store, focus: nil, postMeetingTasks: PostMeetingTaskCoordinator(meetingStore: store),
    initialMeetings: items)
  let target = try #require(items.first { $0.title == "周会" })
  model.selectTag(.project, value: "Apollo", of: target, directory: directory)
  #expect(model.tagError == nil)
  #expect(try store.read(from: first.paths).project == "Apollo")
  #expect(try store.read(from: second.paths).project == nil)
  #expect(model.clientSections.contains { $0.title == "Apollo" && $0.items.count == 1 })
  model.selectTag(.project, value: "星河", of: target, directory: directory)
  #expect(try store.read(from: first.paths).project == "星河")
  model.selectTag(.project, value: "", of: target, directory: directory)
  #expect(try store.read(from: first.paths).project == nil)
  #expect(try store.read(from: first.paths).title == "周会")
  #expect(store.listMeetings().count == 2)
}
