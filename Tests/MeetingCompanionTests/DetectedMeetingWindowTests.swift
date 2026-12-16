import Foundation
import Synchronization
import Testing
@testable import FishMeetingCore
@testable import FishMeetingUI

private struct TestCall: AudioProcessSnapshotProvider, RunningAppLookup, AppFamilyProcessSource {
  let bundle = "com.tencent.meeting"
  let pid: Int32 = 220009
  var identity: AppIdentity { .init(key: bundle, bundleID: bundle, displayName: "腾讯会议") }

  func snapshot() -> [AudioProcessSample] {
    [.init(pid: pid, bundleID: bundle, isRunningInput: true, isRunningOutput: true)]
  }
  func app(pid: Int32) -> RunningAppInfo? {
    guard pid == self.pid else { return nil }
    return .init(pid: pid, bundleID: bundle, localizedName: "腾讯会议", isRegular: true)
  }
  func app(bundleID: String) -> RunningAppInfo? { bundleID == bundle ? app(pid: pid) : nil }
  func regularApp(named name: String) -> RunningAppInfo? { name == "腾讯会议" ? app(pid: pid) : nil }
  func parentPID(of pid: Int32) -> Int32? { nil }
  func familyProcesses(appKey: String) -> [AudioProcessSample] { appKey == bundle ? snapshot() : [] }
}

@Test @MainActor func detectedCallBindsProjectBeforeTranscriptionStarts() async throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  let defaults = try #require(UserDefaults(suiteName: root.lastPathComponent))
  defer {
    try? FileManager.default.removeItem(at: root)
    defaults.removePersistentDomain(forName: root.lastPathComponent)
  }
  let store = MeetingStore(rootDirectory: root.appendingPathComponent("meetings"))
  let dict = DictionaryStore(fileURL: root.appendingPathComponent("词典.txt"))
  try dict.save(["通用名词"])
  try dict.scoped(to: "微积分").save(["拉格朗日"])
  try dict.scoped(to: "Apollo").save(["飞船"])
  _ = try store.createMeeting(title: "周会", language: .auto, providers: [], project: "APOLLO")
  _ = try store.createMeeting(title: "课题", language: .auto, providers: [], project: "光学")
  let coordinator = AppCoordinator(meetingStore: store,
    postMeetingTasks: PostMeetingTaskCoordinator(meetingStore: store, importAPIKey: { nil }),
    nameAlertDefaults: defaults, todoStore: TodoStore(fileURL: root.appendingPathComponent("todos.json")))
  ClientProjectDirectory(defaults: defaults).createProject("空项目")
  let settings = ProviderSettingsStore(defaults: defaults, secretStore: MemorySecrets())
  settings.selectProvider(id: DoubaoRealtimeEngine.providerID, for: .liveTranscriber)
  let mic = FakeMic()
  let device = MicrophoneInputDevice(uid: .init(rawValue: "test"), captureID: .init(rawValue: "test"),
                                     objectID: 1, name: "Test")
  let snapshot = MicrophoneInputDirectorySnapshot(devices: [device], defaultInputUID: device.uid)
  var atStartup: [[String]] = []
  let session = RecordingSession(store: store, systemAudioCapture: FakeSystem(), microphoneCapture: mic,
    inputDeviceMonitor: AudioInputDeviceMonitor(initialSnapshot: snapshot, readSnapshot: { snapshot }),
    dictionaryStore: dict, liveAPIKey: { _ in
      // Stop at the real provider's credential boundary. No keychain, network or audio.
      let project = store.listMeetings().first { $0.metadata.title == "会议" }?.metadata.project
      atStartup.append(try dict.hotwords(for: project))
      throw CancellationError()
    }, completenessScan: { _ in }, diagnosticsRoot: root, diagnosticLedger: .init(disabled: true))
  let call = TestCall()
  let monitor = MicrophoneUsageMonitor(provider: call, lookup: call, ledger: .init(disabled: true),
                                       pollInterval: 3600)
  coordinator.installMeetingDetection(recordingSession: session, providerSettings: settings,
    modelAssetManager: .makePreviewReady(), monitor: monitor, defaults: defaults, familySource: call)
  let controller = try #require(coordinator.meetingDetection)
  defer { controller.invalidate() }
  let now = Date()
  monitor.poll(at: now)
  monitor.poll(at: now.addingTimeInterval(8))
  for _ in 0..<100 where controller.prompt == nil { try await Task.sleep(for: .milliseconds(10)) }
  let shown = try #require(controller.prompt)
  #expect(shown.info.app.bundleID == call.bundle)
  let panel = MeetingPromptPanelController()
  panel.bindActions(controller)
  let model = panel.model
  model.prompt = shown
  model.toggleProjects()
  for _ in 0..<100 where model.projects == nil { try await Task.sleep(for: .milliseconds(10)) }
  let projects = try #require(model.projects)
  #expect(projects.map { $0.lowercased() }.sorted() == ["apollo", "光学", "微积分", "空项目"].sorted())
  model.choose("微积分")
  #expect(model.selectedProject == "微积分")
  #expect(session.phase == .idle)
  controller.startRecording(project: "光学", for: .init(app: call.identity, startedAt: .distantPast))
  #expect(controller.prompt == shown)
  model.start(shown)
  model.start(shown)
  for _ in 0..<100 where session.phase != .recording { try await Task.sleep(for: .milliseconds(10)) }
  #expect(session.phase == .recording)
  #expect(session.sourceApp == shown.info)
  #expect(atStartup == [["拉格朗日", "通用名词"]])
  #expect(mic.starts.withLock { $0 } == 0)
  await session.stop()
  let records = store.listMeetings().filter { $0.metadata.title == "会议" }
  #expect(records.count == 1)
  #expect(records.first?.metadata.project == "微积分")
}

@Test @MainActor func projectChoiceOnlyAppliesToTheDisplayedCall() async throws {
  let first = MeetingPrompt.start(.init(app: TestCall().identity, startedAt: .distantPast))
  let second = MeetingPrompt.start(.init(app: TestCall().identity, startedAt: Date()))
  let model = MeetingPromptViewModel()
  var starts: [String?] = []
  model.onStart = { _, name in starts.append(name) }
  model.loadProjects = { ["研发"] }
  model.prompt = first
  model.toggleProjects()
  for _ in 0..<100 where model.projects == nil { try await Task.sleep(for: .milliseconds(5)) }
  model.choose("不存在")
  #expect(model.choosingProject)
  model.choose("研发")
  model.prompt = first
  #expect(model.selectedProject == "研发")
  model.toggleProjects()
  model.choose(nil)
  #expect(model.selectedProject == nil)
  model.toggleProjects()
  model.choose("研发")
  model.start(first)
  model.toggleProjects()
  model.prompt = second
  await Task.yield()
  #expect(model.projects == nil)
  #expect(!model.choosingProject)
  #expect(model.selectedProject == nil)
  model.start(first)
  model.start(second)
  model.prompt = .stop(second.info)
  model.toggleProjects()
  #expect(!model.choosingProject)
  #expect(starts == ["研发", nil])
}

@Test func pictureWindowsIncludeWebCoursesAndOtherMeetingAppsButExcludeOverlays() throws {
  func window(_ bundle: String, pid: Int32 = 220009, id: UInt32 = 1, layer: Int = 0,
              width: CGFloat = 960, title: String? = " 第三讲：相对论 ") -> MeetingWindowChoice? {
    .init(id: id, pid: pid, bundle: bundle, application: "Browser", title: title,
          layer: layer, size: .init(width: width, height: 540))
  }
  for app in ["com.tencent.meeting", "us.zoom.xos", "com.apple.Safari", "com.google.Chrome",
              "org.mozilla.firefox", "org.example.new-school", ""] {
    let item = try #require(window(app))
    #expect(item.matches(" 相对论 "))
    #expect(item.matches("browser"))
    #expect(!item.matches("无关课程"))
  }
  let small = try #require(window("any", id: 3, layer: 1, width: 640, title: nil))
  #expect(small.title == "Browser")
  let large = try #require(window("any", id: 4))
  #expect(MeetingWindowChoice.sorted([small, large]).map(\.id) == [4, 3])
  #expect(window(FishMeetingUpgrade.bundleID) == nil)
  #expect(window("any", pid: ProcessInfo.processInfo.processIdentifier) == nil)
  #expect(window("com.apple.dock") == nil)
  #expect(window("any", id: 0) == nil)
  #expect(window("any", layer: -1) == nil)
  #expect(window("any", width: 80) == nil)
}
