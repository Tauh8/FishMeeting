import Foundation
import Synchronization
import Testing
@testable import FishMeetingCore
@testable import FishMeetingUI

private struct RecordingFixture {
  let store: MeetingStore
  let paths: MeetingPaths
  let id: UUID
  let root: URL
  let tracks: [MeetingRecordingTrack]

  init(dual: Bool = false) async throws {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    root = folder
    let source = try importFixture(folder)
    let db = MeetingStore(rootDirectory: folder.appendingPathComponent("library"))
    store = db
    let record = try db.createMeeting(title: "演示", language: .auto, providers: [])
    id = record.metadata.id
    paths = record.paths
    _ = try db.updateStatus(.completed, endedAt: Date(), for: record)
    _ = try db.updateTags(project: "演示项目", at: record.paths)
    let file = try await PostMeetingAudioCompressor.makeUploadCopy(of: source)
    defer { try? FileManager.default.removeItem(at: file) }
    try FileManager.default.copyItem(at: file, to: paths.systemAudio)
    if dual {
      try FileManager.default.copyItem(at: file, to: paths.microphoneAudio)
      _ = try db.mutateMetadata(at: record.paths) {
        $0.microphonePauseIntervals = [.init(start: 0, end: 14.25)]
      }
    }
    try Data().write(to: paths.liveTranscript)
    try Data("原笔记".utf8).write(to: paths.notes)
    tracks = await MeetingRecordingTrack.available(at: record.paths)
  }

  func remove() { try? FileManager.default.removeItem(at: root) }
  func request() throws -> RecordingTranscription {
    .init(paths: paths, meetingID: id,
          fingerprint: try store.readTranscriptSnapshot(at: paths).transcriptFingerprint, tracks: tracks)
  }
}

@Test func recoverMissingTranscriptFromBothOriginalTracksInPlace() async throws {
  let fixture = try await RecordingFixture(dual: true)
  defer { fixture.remove() }
  let (store, paths) = (fixture.store, fixture.paths)
  let original = try Data(contentsOf: paths.microphoneAudio)
  let api = MockFileASR()
  #expect(fixture.tracks.map(\.source) == [.others, .me])
  try await fixture.request().run(store: store, makeRecognizer: {
    try DoubaoFileRecognition(apiKey: "test-key", transport: api, interval: .zero)
  }) { _ in }
  let snapshot = try store.readTranscriptSnapshot(at: paths)
  #expect(snapshot.verifiedSource == .cloudBatch)
  #expect(snapshot.metadata.status == .completed)
  #expect(snapshot.metadata.project == "演示项目")
  #expect(snapshot.metadata.id == fixture.id)
  #expect(snapshot.metadata.importedRecording != true)
  #expect(snapshot.metadata.transcriptSource?.model == "volc.seedasr.auc")
  #expect(Set(snapshot.metadata.transcriptSource?.jobIDs ?? []).count == 2)
  #expect(api.state.withLock { $0.uploads } == 2)
  #expect(snapshot.transcript?.contains("[00:00:14] 我：讨论") == true)
  #expect(snapshot.transcript?.contains("[00:00:00] 说话人 1：讨论") == true)
  #expect(store.listMeetings().count == 1)
  #expect(try Data(contentsOf: paths.microphoneAudio) == original)
  #expect(try Data(contentsOf: paths.notes) == Data("原笔记".utf8))
  #expect(try Data(contentsOf: paths.liveTranscript).isEmpty)
  #expect(!store.hasAudioReadLease(for: fixture.id))
  #expect(!snapshot.hasUnfinishedCloudTranscription)
  let index = RecordingPlaybackIndex(paths: paths, snapshot: snapshot)
  #expect(index.clips.count == 6)
  #expect(!index.hasEstimates)
  #expect(index.clips[0]?.source == .others)
  #expect(index.clips[1]?.start == 0.111)
  #expect(index.clips[3]?.source == .me)
  let mic = try #require(index.clips[4])
  #expect(abs(mic.start - 0.111) < 0.001)
}

@Test func archivedDraftAndMinutesSurviveManualFileRecognition() async throws {
  let fixture = try await RecordingFixture()
  defer { fixture.remove() }
  let (store, paths) = (fixture.store, fixture.paths)
  let draft = "[00:00:00] 说话人 1：原稿"
  try store.publishTranscript(draft, source: .init(kind: TranscriptSource.liveTranscript), at: paths)
  _ = try store.setSpeakerName("林夏", for: "说话人 1", at: paths)
  try Data("原纪要".utf8).write(to: paths.minutes)
  let request = try fixture.request()
  let api = MockFileASR()
  try await request.run(store: store, makeRecognizer: {
    try DoubaoFileRecognition(apiKey: "test-key", transport: api, interval: .zero)
  }) { _ in }
  let archived = try #require(FileManager.default.contentsOfDirectory(
    at: paths.transcriptHistory, includingPropertiesForKeys: nil).first)
  #expect(try Data(contentsOf: archived.appendingPathComponent("transcript.md")) == Data(draft.utf8))
  #expect(try store.read(from: MeetingPaths(directory: archived)).speakerNames?["说话人 1"] == "林夏")
  #expect(try store.read(from: paths).speakerNames == nil)
  #expect(try Data(contentsOf: paths.minutes) == Data("原纪要".utf8))
  await #expect(throws: RecordingTranscription.Failure.self) {
    try await request.run(store: store, makeRecognizer: {
      try DoubaoFileRecognition(apiKey: "test-key", transport: api, interval: .zero)
    }) { _ in }
  }
  #expect(api.state.withLock { $0.uploads } == 1)
}

@Test func failedSecondTrackDoesNotReplaceFirstDraftOrSpeakerNames() async throws {
  let fixture = try await RecordingFixture(dual: true)
  defer { fixture.remove() }
  let (store, paths) = (fixture.store, fixture.paths)
  try store.publishTranscript("[00:00:00] 说话人 1：旧记录", at: paths)
  _ = try store.setSpeakerName("林夏", for: "说话人 1", at: paths)
  let previous = try store.readTranscriptSnapshot(at: paths)
  let first = MockFileASR()
  let denied = MockFileASR(deny: true)
  let request = try fixture.request()
  await #expect(throws: DoubaoFileRecognition.Failure.self) {
    try await request.run(store: store, makeRecognizer: {
      let api = first.state.withLock { $0.uploads == 0 } ? first : denied
      return try DoubaoFileRecognition(apiKey: "test-key", transport: api, interval: .zero)
    }) { _ in }
  }
  #expect(first.state.withLock { $0.uploads } == 1)
  #expect(denied.state.withLock { $0.uploads } == 1)
  let current = try store.readTranscriptSnapshot(at: paths)
  #expect(current.transcript == previous.transcript)
  #expect(current.metadata == previous.metadata)
  #expect(!store.hasAudioReadLease(for: fixture.id))
}

@Test func noUploadFromFinalizedOrReplacedRecording() async throws {
  let fixture = try await RecordingFixture()
  defer { fixture.remove() }
  let request = try fixture.request()
  let api = MockFileASR()
  for finalized in [true, false] {
    _ = try fixture.store.mutateMetadata(at: fixture.paths) { $0.finalized = finalized }
    if !finalized {
      try Data("replacement".utf8).write(to: fixture.paths.systemAudio, options: .atomic)
    }
    await #expect(throws: RecordingTranscription.Failure.self) {
      try await request.run(store: fixture.store, makeRecognizer: {
        try DoubaoFileRecognition(apiKey: "test-key", transport: api, interval: .zero)
      }) { _ in }
    }
  }
  #expect(api.state.withLock { $0.uploads } == 0)
  #expect(!fixture.store.hasAudioReadLease(for: fixture.id))
}

@Test func legacyPlaybackUsesUnfilteredTimelineAndOriginalSpeaker() async throws {
  let fixture = try await RecordingFixture(dual: true)
  defer { fixture.remove() }
  let (store, paths) = (fixture.store, fixture.paths)
  let draft = """
    [00:00:02] 其他人：第一句。第二句？
    [00:00:04] 其他人：下一段
    [00:00:15] 我：自己的话。
    """
  try store.publishTranscript(draft, source: .init(kind: TranscriptSource.liveTranscript), at: paths)
  _ = try store.setSpeakerName("我", for: "其他人", at: paths)
  let snapshot = try store.readTranscriptSnapshot(at: paths)
  let index = RecordingPlaybackIndex(paths: paths, snapshot: snapshot)
  #expect(index.hasEstimates)
  let first = try #require(index.clips[0])
  #expect(first.start == 2)
  #expect(first.end < 4.5)
  #expect(first.source == .others)
  let sentence = try #require(first.sentence(in: "第一句。第二句？", atUTF16: 5))
  #expect(sentence.approximate && sentence.start > first.start)
  #expect(index.clips[2]?.source == .me)
  #expect(index.clips[2]?.start == 0.75)
}

@Test func exactPlaybackWithTwoLinesInOneSecondAndWordTimestamps() async throws {
  let fixture = try await RecordingFixture()
  defer { fixture.remove() }
  let (store, paths) = (fixture.store, fixture.paths)
  let writer = try LiveTranscriptWriter(fileURL: paths.liveTranscript)
  let words = [TranscriptWord(text: "你好", t0: 2.5, t1: 3), TranscriptWord(text: "收到", t0: 3.5, t1: 3.95)]
  try await writer.writeImported([
    .init(t0: 2.02, t1: 2.13, text: "嗯", isFinal: true, source: .others),
    .init(t0: 2.46, t1: 4, text: "你好。收到！", isFinal: true, source: .others, words: words),
  ])
  try store.publishTranscript("[00:00:02] 其他人：嗯\n[00:00:02] 其他人：你好。收到！",
    source: .init(kind: TranscriptSource.liveTranscript), at: paths)
  let index = RecordingPlaybackIndex(paths: paths, snapshot: try store.readTranscriptSnapshot(at: paths))
  #expect(!index.hasEstimates)
  #expect(index.clips[0]?.start == 2.02)
  let line = try #require(index.clips[1])
  #expect(line.start == 2.46)
  let second = try #require(line.sentence(in: "你好。收到！", atUTF16: 4))
  #expect(!second.approximate && second.start == 3.5 && second.end == 3.95)
}

@Test @MainActor func libraryOffersMissingTranscriptAndBlocksDuplicateRequests() async throws {
  let fixture = try await RecordingFixture()
  defer { fixture.remove() }
  let (store, paths) = (fixture.store, fixture.paths)
  let tasks = PostMeetingTaskCoordinator(meetingStore: store, importAPIKey: { nil })
  let model = MeetingLibraryModel(meetingStore: store, focus: paths.directory, postMeetingTasks: tasks)
  model.reload()
  await model.waitForReload()
  let item = try #require(model.selectedItem)
  #expect(model.preferredLandingTab(for: item) == .transcript)
  #expect(model.recordingBlock(for: item) == nil)
  #expect(!model.submitRecording(item, tracks: []))
  #expect(model.submitRecording(item, tracks: fixture.tracks))
  #expect(!model.submitRecording(item, tracks: fixture.tracks))
  #expect(model.postMeetingStage(for: item).isRunning)
  for _ in 0..<100 where tasks.hasActiveTasks { try await Task.sleep(for: .milliseconds(10)) }
  #expect(!tasks.hasActiveTasks)
  guard case .failed(let reason) = model.recordingStage(for: item) else {
    Issue.record("Missing key should leave a retryable failure")
    return
  }
  #expect(reason.contains("API Key"))
  #expect(tasks.transcriptionFailureCause(for: paths.directory) == .transcriptionCredentials)
  #expect(try store.readTranscriptSnapshot(at: paths).transcript == nil)
  await model.waitForReload()
  #expect(model.recordingBlock(for: item) == nil)
}

@Test @MainActor func failedManualRetryKeepsAnExistingLiveTranscriptUsable() async throws {
  let fixture = try await RecordingFixture()
  defer { fixture.remove() }
  let (store, paths) = (fixture.store, fixture.paths)
  _ = try store.mutateMetadata(at: paths) {
    $0.postMeetingStageHistory = [.init(stage: "processingStarted", detail: TranscriptSource.liveTranscript)]
  }
  let original = "[00:00:00] 其他人：保留的现场发言。"
  try store.publishTranscript(original, source: .init(kind: TranscriptSource.liveTranscript), at: paths)
  let tasks = PostMeetingTaskCoordinator(meetingStore: store, importAPIKey: { nil })
  let model = MeetingLibraryModel(meetingStore: store, focus: paths.directory, postMeetingTasks: tasks)
  model.reload()
  await model.waitForReload()
  let item = try #require(model.selectedItem)
  #expect(item.lastRunWasLiveTranscript)
  #expect(model.submitRecording(item, tracks: fixture.tracks))
  #expect(!model.isDeletable(item))
  for _ in 0..<100 where tasks.hasActiveTasks { try await Task.sleep(for: .milliseconds(10)) }
  await model.waitForReload()
  let current = try #require(model.selectedItem)
  #expect(model.isDeletable(current))
  #expect(model.pipelineState(for: current).transcription == .completed)
  #expect(try store.readTranscriptSnapshot(at: paths).transcript == original)
}

@Test func cancelledFileRecognitionCannotPublishOrResubmit() async throws {
  let fixture = try await RecordingFixture()
  defer { fixture.remove() }
  let api = MockFileASR()
  let request = try fixture.request()
  let job = Task {
    try await request.run(store: fixture.store, makeRecognizer: {
      try DoubaoFileRecognition(apiKey: "test-key", transport: api, interval: .seconds(10))
    }) { _ in }
  }
  for _ in 0..<200 where api.state.withLock({ $0.uploads == 0 }) {
    try await Task.sleep(for: .milliseconds(10))
  }
  job.cancel()
  await #expect(throws: CancellationError.self) { try await job.value }
  #expect(api.state.withLock { $0.uploads } == 1)
  #expect(try fixture.store.readTranscriptSnapshot(at: fixture.paths).transcript == nil)
  #expect(!fixture.store.hasAudioReadLease(for: fixture.id))
}
