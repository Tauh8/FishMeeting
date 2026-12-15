import AppKit
import Combine
import CoreImage
import FishMeetingCore
@preconcurrency import ScreenCaptureKit
import SwiftUI

struct MeetingPictureButton: View {
  @ObservedObject var session: RecordingSession
  var inHome = false
  @ObservedObject private var picture = MeetingPicture.shared
  @State private var choosing = false

  var body: some View {
    Group {
      if inHome {
        Button(action: show) {
          FishQuickAction(symbol: picture.active ? "pip.fill" : "pip",
                          title: picture.active ? "显示画中画" : (picture.selecting ? "取消选择" : "腾讯会议画中画"),
                          detail: picture.active || picture.selecting ? instructions : "选择会议窗口，自动捕捉翻页",
                          tint: Tokens.V1.Color.iris)
        }
        .buttonStyle(FishActionStyle())
        .help(instructions)
        .accessibilityHint(instructions)
        if !picture.active && !picture.selecting {
          Text("截图保存在本机，提取的文字会发送给纪要模型。")
            .font(.system(size: 11)).foregroundStyle(Tokens.V1.Color.ink3)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 16).padding(.bottom, 12)
        }
      } else {
        RailButton(systemImage: picture.active ? "pip.fill" : "pip.enter",
          label: "画中画", isOn: picture.active, statusDotIdentifier: nil, action: show)
          .help("锁定腾讯会议窗口，自动保存翻页画面")
      }
    }
    .sheet(isPresented: $choosing) { WindowChooser(session: session) }
  }

  private var instructions: String {
    if picture.selecting { return "正在等待系统选择。请点选腾讯会议窗口，并确认共享此窗口。" }
    if picture.active { return "已锁定窗口。录制期间自动保存翻页画面。" }
    return "只跟踪选中的窗口。截图保存在本机，提取的文字会发送给纪要模型。"
  }

  private func show() {
    if picture.selecting { picture.cancelSelection(); return }
    if picture.active { picture.show() }
    else if #available(macOS 15.2, *), !CGPreflightScreenCaptureAccess() {
      picture.chooseOnce(session)
    } else { choosing = true }
  }
}

private struct WindowChooser: View {
  let session: RecordingSession
  @Environment(\.dismiss) private var dismiss
  @State private var windows: [SCWindow] = []
  @State private var loading = true
  @State private var denied = false
  @State private var refresh = 0

  var body: some View {
    VStack(alignment: .leading, spacing: 14) {
      Label("选择腾讯会议窗口", systemImage: "macwindow.on.rectangle").font(.title2.bold())
      Text("仅捕获所选窗口。截图保存在本机，生成纪要时会将提取的文字发送给你的纪要模型。请先征得参会者同意。")
        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      Divider()
      if loading {
        ProgressView().controlSize(.small)
      } else if denied {
        Text("需要在「系统设置 → 隐私与安全性 → 屏幕与系统音频录制」允许 FishMeeting 访问屏幕。")
        Button("打开系统设置") {
          if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture") {
            NSWorkspace.shared.open(url)
          }
        }
      } else if windows.isEmpty {
        Text("没有可用的腾讯会议窗口。请先入会并取消最小化，再刷新。")
      } else {
        ScrollView {
          VStack(spacing: 6) {
            ForEach(windows, id: \.windowID) { window in
              Button {
                MeetingPicture.shared.start(window, session: session)
                dismiss()
              } label: {
                HStack {
                  Image(systemName: "macwindow")
                  Text(window.title?.isEmpty == false ? window.title! : "腾讯会议").lineLimit(1)
                  Spacer()
                  Text("\(Int(window.frame.width)) × \(Int(window.frame.height))").foregroundStyle(.secondary)
                  Image(systemName: "lock")
                }.padding(12).background(Tokens.V1.Color.paper3, in: RoundedRectangle(cornerRadius: 8))
              }.buttonStyle(.plain)
            }
          }
        }.frame(height: min(220, CGFloat(windows.count) * 52))
      }
      Divider()
      HStack {
        Button("刷新") { refresh += 1 }.disabled(loading)
        Spacer()
        Button("取消") { dismiss() }.keyboardShortcut(.cancelAction)
      }
    }
    .padding(22).frame(width: 480)
    .task(id: refresh) {
      loading = true
      defer { loading = false }
      do {
        let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        windows = content.windows.filter { window in
          guard let app = window.owningApplication else { return false }
          return (app.bundleIdentifier == "com.tencent.meeting" || app.bundleIdentifier.hasPrefix("com.tencent.meeting."))
            && window.windowLayer == 0 && window.frame.width >= 240 && window.frame.height >= 140
        }.sorted { $0.frame.width * $0.frame.height > $1.frame.width * $1.frame.height }
        denied = false
      } catch { denied = true }
    }
  }
}

private final class PictureFrames: NSObject, SCStreamOutput, SCStreamDelegate, @unchecked Sendable {
  let pipe = AsyncStream.makeStream(of: CGImage.self, bufferingPolicy: .bufferingNewest(1))
  private let context = CIContext(options: [.cacheIntermediates: false])

  func stream(_ stream: SCStream, didStopWithError error: Error) { pipe.continuation.finish() }

  func stream(_ stream: SCStream, didOutputSampleBuffer buffer: CMSampleBuffer, of type: SCStreamOutputType) {
    guard type == .screen, buffer.isValid, let pixelBuffer = buffer.imageBuffer,
      let attachments = CMSampleBufferGetSampleAttachmentsArray(buffer, createIfNecessary: false)
        as? [[SCStreamFrameInfo: Any]],
      let status = attachments.first?[.status] as? Int, status == SCFrameStatus.complete.rawValue
    else { return }
    autoreleasepool {
      let ci = CIImage(cvPixelBuffer: pixelBuffer)
      if let image = context.createCGImage(ci, from: ci.extent) { pipe.continuation.yield(image) }
    }
  }
}

@MainActor private final class MeetingPicture: NSObject, ObservableObject, NSWindowDelegate {
  static let shared = MeetingPicture()
  @Published private(set) var active = false
  @Published private(set) var image: CGImage?
  @Published private(set) var message = ""
  @Published private(set) var count = 0
  @Published private(set) var canSave = false
  private var panel: NSPanel?
  private var stream: SCStream?
  private var frames: PictureFrames?
  private var renderTask: Task<Void, Never>?
  private var scanTask: Task<Void, Never>?
  private var phaseToken: AnyCancellable?
  private var manual = false
  private var generation = UUID()

  func show() { panel?.orderFrontRegardless() }
  func takeShot() { if canSave { manual = true } }

  @Published private(set) var selecting = false
  private weak var selectionSession: RecordingSession?

  func cancelSelection() {
    if #available(macOS 15.2, *) { finishPicking(nil) }
  }

  @available(macOS 15.2, *)
  func chooseOnce(_ session: RecordingSession) {
    guard selectionSession == nil else { return }
    selecting = true
    selectionSession = session
    let picker = SCContentSharingPicker.shared
    var options = SCContentSharingPickerConfiguration()
    options.allowedPickerModes = [.singleWindow]
    options.allowsChangingSelectedContent = false
    options.excludedBundleIDs = Array(Set(NSWorkspace.shared.runningApplications.compactMap(\.bundleIdentifier)
      .filter { !$0.hasPrefix("com.tencent.meeting") }))
    picker.defaultConfiguration = options
    picker.add(self)
    picker.isActive = true
    picker.present(using: .window)
  }

  func start(_ target: SCWindow, session: RecordingSession, filter: SCContentFilter? = nil) {
    stop()
    let token = generation
    count = 0
    active = true
    message = "连接窗口中…"
    let window = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 400, height: 267),
      styleMask: [.titled, .closable, .resizable, .nonactivatingPanel], backing: .buffered, defer: false)
    window.title = "腾讯会议 · " + (target.title ?? "画中画")
    window.level = .floating
    window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
    window.isReleasedWhenClosed = false
    window.hidesOnDeactivate = false
    window.minSize = NSSize(width: 310, height: 180)
    window.isMovableByWindowBackground = true
    window.contentView = NSHostingView(rootView: PictureView(picture: self))
    if let bounds = NSScreen.main?.visibleFrame {
      window.setFrameOrigin(NSPoint(x: bounds.maxX - 424, y: bounds.minY + 24))
    }
    window.delegate = self
    panel = window
    show()
    let config = SCStreamConfiguration()
    config.width = min(1600, Int(target.frame.width * 2))
    config.height = min(1600, max(1, Int(CGFloat(config.width) * target.frame.height / target.frame.width)))
    config.width = Int(CGFloat(config.height) * target.frame.width / target.frame.height)
    config.minimumFrameInterval = CMTime(value: 1, timescale: 10)
    config.queueDepth = 3
    config.showsCursor = false
    config.capturesAudio = false
    let sink = PictureFrames()
    frames = sink
    let stream = SCStream(filter: filter ?? SCContentFilter(desktopIndependentWindow: target),
      configuration: config, delegate: sink)
    self.stream = stream
    phaseToken = session.$phase.dropFirst().sink { [weak self] phase in
      if phase == .stopping || phase == .completed || phase == .failed { self?.stop() }
    }
    renderTask = Task {
      do {
        try stream.addStreamOutput(sink, type: .screen,
          sampleHandlerQueue: DispatchQueue(label: "companion.slides", qos: .userInitiated))
        try await stream.startCapture()
        guard token == generation else { try? await stream.stopCapture(); return }
        for await frame in sink.pipe.stream {
          guard !Task.isCancelled, token == generation else { return }
          image = frame
        }
      } catch { }
      guard generation == token else { return }
      scanTask?.cancel()
      canSave = false
      image = nil
      message = "窗口连接中断，请关闭后重新选择"
    }
    scanTask = Task {
      var detector = SlideChangeDetector()
      while !Task.isCancelled, token == generation {
        try? await Task.sleep(for: .milliseconds(650))
        guard !Task.isCancelled, token == generation else { return }
        canSave = session.phase == .recording && session.sleepPause == nil && image != nil
        guard canSave, let image, let directory = session.currentMeetingDirectory else {
          manual = false
          message = session.sleepPause != nil ? "已暂停截屏" : (image == nil ? "等待窗口画面" : "预览中 · 开始记录后自动截屏")
          continue
        }
        let seconds = session.meetingElapsed()
        let fingerprint = SlideChangeDetector.fingerprint(image)
        guard detector.shouldSave(fingerprint, at: seconds, manual: manual) else {
          if !message.contains("失败") { message = "已锁定 · 自动截屏" }
          continue
        }
        manual = false
        message = "正在识别文字…"
        do {
          try await Task.detached(priority: .utility) {
            try MeetingSlides.save(image, at: seconds, in: directory)
          }.value
          guard generation == token else { return }
          count += 1
          message = "已锁定 · 自动截屏"
        } catch {
          guard generation == token else { return }
          message = "截图或文字识别失败"
        }
      }
    }
  }

  func windowWillClose(_ notification: Notification) { stop() }
  func stop() {
    generation = UUID()
    if SCContentSharingPicker.shared.isActive && selectionSession == nil && stream != nil {
      SCContentSharingPicker.shared.isActive = false
    }
    phaseToken = nil
    scanTask?.cancel()
    renderTask?.cancel()
    scanTask = nil
    renderTask = nil
    frames?.pipe.continuation.finish()
    frames = nil
    if let stream { Task { try? await stream.stopCapture() } }
    stream = nil
    panel?.delegate = nil
    panel?.orderOut(nil)
    panel = nil
    image = nil
    manual = false
    active = false
    canSave = false
  }
}

@available(macOS 15.2, *)
extension MeetingPicture: SCContentSharingPickerObserver {
  private func finishPicking(_ filter: SCContentFilter?, failed: Bool = false) {
    guard let session = selectionSession else { return }
    selectionSession = nil
    selecting = false
    let picker = SCContentSharingPicker.shared
    picker.remove(self)
    if let filter, filter.includedWindows.count == 1, let window = filter.includedWindows.first,
       let bundle = window.owningApplication?.bundleIdentifier,
       (bundle == "com.tencent.meeting" || bundle.hasPrefix("com.tencent.meeting.")),
       window.frame.width >= 160, window.frame.height >= 90 {
      start(window, session: session, filter: filter)
    } else {
      picker.isActive = false
      if filter != nil || failed {
        let alert = NSAlert()
        alert.messageText = "未能锁定腾讯会议窗口"
        alert.informativeText = "请先打开腾讯会议，取消最小化，再从系统窗口选择器中点选会议画面。"
        if let main = NSApp.mainWindow { alert.beginSheetModal(for: main) }
      }
    }
  }

  nonisolated func contentSharingPicker(_ picker: SCContentSharingPicker, didCancelFor stream: SCStream?) {
    Task { @MainActor in self.finishPicking(nil) }
  }
  nonisolated func contentSharingPicker(_ picker: SCContentSharingPicker,
    didUpdateWith filter: SCContentFilter, for stream: SCStream?) {
    Task { @MainActor in self.finishPicking(filter) }
  }
  nonisolated func contentSharingPickerStartDidFailWithError(_ error: Error) {
    Task { @MainActor in self.finishPicking(nil, failed: true) }
  }
}

private struct PictureView: View {
  @ObservedObject var picture: MeetingPicture
  var body: some View {
    VStack(spacing: 0) {
      ZStack {
        Color.black
        if let image = picture.image {
          Image(decorative: image, scale: 1).resizable().scaledToFit()
        } else {
          Image(systemName: "pip").font(.largeTitle).foregroundStyle(.white)
        }
      }
      HStack {
        Image(systemName: "lock.fill")
        Text(picture.message).lineLimit(1)
        Spacer()
        Text("\(picture.count) 张").monospacedDigit()
        Button { picture.takeShot() } label: { Image(systemName: "camera") }
          .help("立即截屏").disabled(!picture.canSave)
        Button("结束") { picture.stop() }.help("结束画中画，继续录音")
      }.font(.caption).padding(8)
    }
  }
}

struct SlideFolderButton: View {
  let directory: URL
  @State private var count = 0
  var body: some View {
    Group {
      if count > 0 {
        Button { NSWorkspace.shared.open(MeetingSlides.directory(directory)) } label: {
          Label("画面 \(count)", systemImage: "photo.on.rectangle")
        }.buttonStyle(.v1Outline).help("查看本场截图与文字")
      }
    }.task(id: directory) {
      let url = MeetingSlides.directory(directory)
      count = await Task.detached {
        (try? FileManager.default.contentsOfDirectory(atPath: url.path).filter { $0.hasSuffix(".jpg") }.count) ?? 0
      }.value
    }
  }
}
