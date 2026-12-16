import Foundation
import Testing
@testable import FishMeetingCore
@testable import FishMeetingUI

private struct PlatformSample: Sendable, RunningAppLookup {
  let bundle: String
  let name: String
  let title: String
  init(_ bundle: String, _ name: String, _ title: String) {
    self.bundle = bundle
    self.name = name
    self.title = title
  }
  var key: AppIdentity { .init(key: bundle, bundleID: bundle, displayName: name) }
  func app(pid: Int32) -> RunningAppInfo? {
    guard pid == 41001 else { return nil }
    return .init(pid: pid, bundleID: bundle, localizedName: name, isRegular: true)
  }
  func app(bundleID: String) -> RunningAppInfo? { bundleID == bundle ? app(pid: 41001) : nil }
  func regularApp(named value: String) -> RunningAppInfo? { value == name ? app(pid: 41001) : nil }
  func parentPID(of pid: Int32) -> Int32? { nil }
  func window(_ id: UInt32 = 777, title: String? = nil) -> MeetingWindowEvidence {
    .init(id: id, pid: 41001, bundle: bundle, title: title ?? self.title, size: .init(width: 950, height: 620))
  }
  func output(mic: Bool = false) -> [AudioProcessSample] {
    [.init(pid: 41001, bundleID: bundle, isRunningInput: mic, isRunningOutput: true)]
  }
  func detector() -> MeetingCallDetector {
    .init(resolver: MeetingAppIdentityResolver(lookup: self, selfPID: 2))
  }
}

private let clients = [
  PlatformSample("com.tencent.meeting", "腾讯会议", "快速会议 - 腾讯会议"),
  PlatformSample("com.bytedance.macos.feishu", "飞书", "飞书会议 · 月度沟通"),
  PlatformSample("com.electron.lark", "Lark", "Lark Meeting - Test"),
  PlatformSample("com.alibaba.DingTalkMac", "钉钉", "钉钉视频会议"),
  PlatformSample("com.tencent.WeWorkMac", "企业微信", "企业微信会议"),
  PlatformSample("com.microsoft.teams2", "Microsoft Teams", "Meeting | Design | Microsoft Teams"),
  PlatformSample("us.zoom.xos", "Zoom Workplace", "Zoom Meeting"),
  PlatformSample("Cisco-Systems.Spark", "Webex", "Webex Meetings"),
  PlatformSample("com.huawei.hwmeeting", "华为云会议", "华为云会议 · 课题讨论"),
  PlatformSample("com.eeo.classin", "ClassIn", "课程直播"),
  PlatformSample("com.citrolabs.ego.lite", "Ego", "Meet - abc-defg-hij"),
  PlatformSample("com.google.Chrome", "Chrome", "Week 3 - Google Meet"),
  PlatformSample("com.microsoft.edgemac", "Edge", "Webex Meetings - Week 3"),
  PlatformSample("com.apple.Safari", "Safari", "离散数学 - 中国大学MOOC"),
  PlatformSample("org.mozilla.firefox", "Firefox", "线性代数 - 学堂在线"),
  PlatformSample("company.thebrowser.Browser", "Arc", "信号处理 · 雨课堂")
]
private let browser = PlatformSample("com.citrolabs.ego.lite", "Ego", "高等数学 · 雨课堂")
private func at(_ seconds: Double) -> Date { Date(timeIntervalSince1970: seconds) }

@Test private func mutedCallNeedsStableAudioAndMatchingRoom() {
  for client in clients {
    var d = client.detector()
    let sound = client.output()
    let window = client.window()
    _ = d.ingest([], at: at(0), windows: [window])
    _ = d.ingest(sound, at: at(1), windows: [])
    _ = d.ingest(sound, at: at(10), windows: [])
    #expect(d.promptCandidates.isEmpty)
    _ = d.ingest(sound, at: at(11), windows: [window])
    _ = d.ingest(sound, at: at(15.9), windows: [window])
    #expect(d.promptCandidates.isEmpty)
    _ = d.ingest(sound, at: at(16), windows: [window])
    #expect(d.promptCandidates.first?.windows.first?.id == window.id, "Missing \(client.name)")
    #expect(d.promptCandidates.first?.startedAt == at(11))
    #expect(d.ingest(sound, at: at(19), windows: [window]).isEmpty)
  }
}

@Test private func ordinaryBrowserMediaAndLobbiesNeverArm() {
  for title in ["新标签页", "腾讯会议使用教程 - YouTube", "Meet - Google Search", "雨课堂 - 百度搜索",
                "Google Meet", "腾讯会议 - 加入会议", "课程介绍 - 雨课堂", "高等数学_哔哩哔哩",
                "设备测试 · Zoom Meeting", "腾讯会议 - 会议详情", "Google Meet - ready to join"] {
    let result = MeetingSignal.evaluate(app: browser.key, duplex: true, windows: [browser.window(title: title)],
                                        options: .init())
    #expect(!result.canStart, "False positive for \(title)")
  }
  let app = clients[0]
  let deviceTest = app.window(2, title: "腾讯会议 / 音频设置")
  let home = app.window(1, title: "腾讯会议")
  #expect(!MeetingSignal.evaluate(app: app.key, duplex: true, windows: [home, deviceTest], options: .init()).canStart)
  let active = MeetingSignal.evaluate(app: app.key, duplex: false, windows: [home, app.window()], options: .init())
  #expect(active.windows == [app.window()])
  #expect(!MeetingSignal.evaluate(app: app.key, duplex: false, windows: [browser.window()], options: .init()).canStart)
  #expect(!MeetingSignal.evaluate(app: app.key, duplex: false, windows: nil, options: .init()).canStart)
  #expect(MeetingSignal.evaluate(app: app.key, duplex: true, windows: nil, options: .init()).canStart)
  var d = app.detector()
  d.userExcludedAppKeys = [app.bundle]
  for time in [0.0, 8.0] { _ = d.ingest(app.output(mic: true), at: at(time), windows: [app.window()]) }
  #expect(d.promptCandidates.isEmpty)
}

@Test private func browserSiteAndCategoryBoundaries() throws {
  func site(_ address: String) -> MeetingSite? { URL(string: address).flatMap(MeetingSite.classify) }
  #expect(site("https://meet.google.com/abc-defg-hij?foo=1") == .google)
  #expect(site("https://zoom.us/wc/12345/join") == .zoom)
  #expect(site("https://www.icourse163.org/learn/1234") == .lesson)
  #expect(site("https://www.xuetangx.com/learn/1") == .lesson)
  #expect(site("https://meet.google.com/") == nil)
  #expect(site("https://meet.google.com.example.org/abc-defg-hij") == nil)
  #expect(site("https://example.org/?url=https://zoom.us/wc/1") == nil)
  #expect(site("https://notcoursera.org/learn/123") == nil)
  var options = MeetingDetectionOptions()
  var doc = browser.window(title: "微分方程")
  doc.site = .lesson
  let meetup = browser.window(title: "Meet - abc-defg-hij")
  func signal(_ w: MeetingWindowEvidence, _ duplex: Bool = false) -> MeetingSignal {
    MeetingSignal.evaluate(app: browser.key, duplex: duplex, windows: [w], options: options)
  }
  #expect(signal(doc).canStart)
  options.lessons = false
  #expect(!signal(doc, true).canStart)
  #expect(signal(meetup).canStart)
  options.muted = false
  #expect(!signal(meetup).canStart)
  #expect(signal(meetup, true).canStart)
  options.webMeetings = false
  #expect(!signal(meetup, true).canStart)
}

@Test private func briefDropAndIgnoredReconnectDoNotRepeatCalls() {
  let app = clients[1]
  var d = app.detector()
  func sound(_ seconds: Double, _ id: UInt32 = 10) -> [MeetingDetectionEvent] {
    d.ingest(app.output(), at: at(seconds), windows: [app.window(id)])
  }
  _ = sound(0)
  _ = sound(6)
  let original = d.promptCandidates
  #expect(original.count == 1)
  _ = d.ingest([], at: at(7))
  _ = d.ingest([], at: at(12))
  _ = sound(13)
  #expect(d.promptCandidates == original)
  d.ignore(appKey: app.bundle)
  _ = d.ingest([], at: at(14))
  _ = d.ingest([], at: at(25))
  _ = sound(26)
  _ = sound(32)
  #expect(d.promptCandidates.isEmpty)
  _ = d.ingest([], at: at(33))
  _ = d.ingest([], at: at(44))
  _ = sound(45, 22)
  _ = sound(50, 22)
  #expect(d.promptCandidates.count == 1)
  d.recordingDidStart(tracking: app.bundle)
  _ = d.ingest([], at: at(52))
  let events = d.ingest([], at: at(63)) + d.ingest([], at: at(78))
  #expect(events.filter { if case .stopPromptDue = $0 { return true }; return false }.count == 1)
}

@Test private func helpersUseTheSameAppAsAudioCapture() {
  for (owner, child) in [(browser, "com.citrolabs.ego.helper.Renderer"),
                         (clients[0], "com.tencent.meeting.services.wmexternal"),
                         (clients[6], "us.zoom.CptHost"), (clients[1], "com.bytedance.macos.feishu.helper")] {
    let resolver = MeetingAppIdentityResolver(lookup: owner, selfPID: 42)
    let sound = AudioProcessSample(pid: 41002, parentPID: 41001, bundleID: child,
                                   isRunningInput: false, isRunningOutput: true)
    #expect(resolver.resolve(sound) == .app(owner.key))
  }
}

@Test @MainActor private func promptCannotSilentlySwitchTargets() {
  let model = MeetingPromptViewModel()
  model.autoPicture = { true }
  var info = MeetingCallInfo(app: browser.key, startedAt: at(1))
  info.windows = [browser.window()]
  model.prompt = .start(info)
  #expect(model.selectedWindow == 777)
  model.togglePicture()
  #expect(model.selectedWindow == nil)
  model.togglePicture()
  info.windows = [browser.window(title: "另一个标签页")]
  model.prompt = .start(info)
  #expect(model.selectedWindow == nil)
  info.startedAt = at(33)
  info.windows = [browser.window(), browser.window(45, title: "第二课 · 学堂在线")]
  model.prompt = .start(info)
  #expect(model.selectedWindow == nil)
  model.togglePicture()
  #expect(model.choosingWindow)
  model.choosePicture(browser.window(555))
  #expect(model.selectedWindow == nil)
  model.choosePicture(info.windows[1])
  #expect(model.selectedWindow == 45)
  info.windows.removeLast()
  model.prompt = .start(info)
  #expect(model.selectedWindow == nil)
}

@Test @MainActor private func detectionPreferencesAreIndependentAndPersist() throws {
  let suite = "test.meeting-detection." + UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: suite))
  defer { defaults.removePersistentDomain(forName: suite) }
  let prefs = MeetingDetectionPreferencesStore(defaults: defaults)
  #expect(prefs.options == MeetingDetectionOptions())
  #expect(prefs.features.contains(.autoPicture))
  #expect(!prefs.options.browserDocuments)
  let call = PlatformSample("com.tencent.xinWeChat", "微信", "语音通话")
  #expect(!MeetingSignal.evaluate(app: call.key, duplex: true, windows: nil, options: prefs.options).canStart)
  prefs.set(.personalCalls, enabled: true)
  prefs.set(.lessons, enabled: false)
  prefs.set(.autoPicture, enabled: false)
  prefs.exclude(key: "us.zoom.xos", name: "Zoom")
  let loaded = MeetingDetectionPreferencesStore(defaults: defaults)
  #expect(loaded.excludedKeys.contains("us.zoom.xos"))
  #expect(loaded.options.webMeetings && !loaded.options.lessons)
  #expect(!loaded.features.contains(.autoPicture))
  #expect(MeetingSignal.evaluate(app: call.key, duplex: true, windows: nil, options: loaded.options).canStart)
}

@Test private func onlyOutputAppsInScopeAreEligibleToReadWindowMetadata() {
  let app = clients[0]
  var d = app.detector()
  let mic = AudioProcessSample(pid: 41001, bundleID: app.bundle, isRunningInput: true, isRunningOutput: false)
  #expect(d.windowSources([mic]).isEmpty)
  #expect(d.windowSources(app.output()) == [app.key])
  d.userExcludedAppKeys = [app.bundle]
  #expect(d.windowSources(app.output()).isEmpty)
  var web = browser.detector()
  web.options.lessons = false
  web.options.webMeetings = false
  #expect(web.windowSources(browser.output()).isEmpty)
}
