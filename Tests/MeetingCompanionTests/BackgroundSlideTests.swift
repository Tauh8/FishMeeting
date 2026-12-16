import AppKit
import Foundation
import Testing
@testable import FishMeetingCore
@testable import FishMeetingUI

@MainActor private final class TestSlides: SlideSource {
  var latest = SlideFrame.waiting
  var starts = 0
  var stops = 0
  var fail = false
  func start() async throws {
    starts += 1
    if fail { throw CocoaError(.fileReadNoPermission) }
  }
  func stop() async { stops += 1 }
}

@MainActor private func slideSession(_ root: URL) -> RecordingSession {
  RecordingSession(store: MeetingStore(rootDirectory: root), systemAudioCapture: FakeSystem(),
    microphoneCapture: FakeMic(), completenessScan: { _ in }, diagnosticsRoot: root,
    diagnosticLedger: .init(disabled: true))
}

@MainActor private func eventually(_ ready: () -> Bool) async throws {
  let timeout = ContinuousClock.now + .seconds(6)
  while !ready() && ContinuousClock.now < timeout { try await Task.sleep(for: .milliseconds(25)) }
  try #require(ready())
}

@Test @MainActor func captureWaitsForRecordingHonorsPauseAndStopsWithoutDesktopPreview() async throws {
  let root = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let session = slideSession(root), capture = MeetingPicture(), source = TestSlides()
  source.latest = .image(try slideFixture(2))
  let panels = NSApp?.windows.compactMap { ($0 as? NSPanel)?.windowNumber } ?? []
  capture.arm(source, application: "模拟网课", session: session)
  #expect(capture.status == .armed && source.starts == 0)
  try #require(await session.start(language: .auto, providers: []))
  let directory = try #require(session.currentMeetingDirectory)
  var writes = 0
  let observer = capture.slidesDidChange.sink { if $0 == directory { writes += 1 } }
  defer { observer.cancel() }
  try await eventually { writes == 1 }
  #expect(source.starts == 1)
  #expect(AssistantSlide.list(directory).count == 1)
  #expect((NSApp?.windows.compactMap { ($0 as? NSPanel)?.windowNumber } ?? []) == panels)
  await session.beginPause(cause: .manual)?.value
  try await eventually { capture.status == .paused }
  capture.takeShot()
  #expect(writes == 1)
  try #require(await session.resumePause())
  try await eventually { capture.status == .capturing }
  capture.takeShot()
  try await eventually { writes == 2 }
  #expect(AssistantSlide.list(directory).count == 2)
  await session.stop()
  try await eventually { source.stops == 1 }
  #expect(!capture.active && capture.status == .idle)
  try #require(await session.start(language: .auto, providers: []))
  #expect(source.starts == 1 && !capture.active)
  await session.stop()
}

@Test @MainActor func switchingOrLosingWindowNeverStopsAudioOrReusesPriorFrames() async throws {
  let root = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let session = slideSession(root), capture = MeetingPicture()
  let first = TestSlides(), replacement = TestSlides(), denied = TestSlides()
  first.latest = .image(try slideFixture(3))
  denied.fail = true
  try #require(await session.start(language: .auto, providers: []))
  let directory = try #require(session.currentMeetingDirectory)
  capture.arm(first, application: "窗口 A", session: session)
  try await eventually { first.starts == 1 }
  capture.arm(replacement, application: "窗口 B", session: session)
  try await eventually { first.stops == 1 && replacement.starts == 1 && capture.status == .waiting }
  replacement.latest = .ended
  try await eventually { capture.status.hasError && replacement.stops == 1 }
  #expect(!capture.active && session.phase == .recording)
  capture.arm(denied, application: "权限不足", session: session)
  try await eventually { capture.status.hasError && !capture.active }
  #expect(AssistantSlide.list(directory).isEmpty)
  capture.arm(TestSlides(), application: "窗口 C", session: session)
  capture.stop()
  #expect(session.phase == .recording && capture.status == .idle)
  await session.stop()
}

@Test @MainActor func minutesGalleryListsOnlyVisiblePagesInChronologicalOrder() async throws {
  let root = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let store = MeetingStore(rootDirectory: root)
  let record = try store.createMeeting(title: "示例课程", language: .auto, providers: [])
  var metadata = record.metadata
  metadata.excludedRanges = [.init(start: 5, end: 7, origin: "test")]
  try store.write(metadata, to: record.paths)
  let directory = record.paths.directory
  for second in [9, 6, 3, 1] {
    try MeetingSlides.save(slideFixture(second), at: Double(second), in: directory)
  }
  var context = InsightContext.load(directory)
  context.edits.hidden.insert(3000)
  try context.save()
  let visible = AssistantSlide.list(directory)
  #expect(visible.map(\.id) == [1000, 9000])
  let page = try #require(visible.first)
  let thumb = try #require(await slideThumbnail(page.url, size: 32))
  #expect(thumb.width <= 32 && thumb.height <= 32)
}
