import AppKit
import Combine
import CoreImage
import FishMeetingCore
@preconcurrency import ScreenCaptureKit
import SwiftUI
import Synchronization

struct MeetingPictureButton: View {
  @ObservedObject var session: RecordingSession
  var inHome = false
  @ObservedObject private var picture = MeetingPicture.shared
  @State private var choosing = false
  @State private var managing = false

  var body: some View {
    Group {
      if inHome {
        Button(action: show) {
          FishQuickAction(symbol: symbol, title: picture.selecting ? "取消选择" : "自动截屏",
                          detail: instructions, tint: Tokens.V1.Color.iris)
        }
        .buttonStyle(FishActionStyle())
      } else {
        RailButton(systemImage: symbol, label: picture.selecting ? "取消" : "截屏",
          isOn: picture.active, statusDotIdentifier: picture.status.hasError ? "picture.error" : nil, action: show)
      }
    }
    .help(instructions)
    .accessibilityHint(instructions)
    .runtimeAccessibilityIdentifier(inHome ? "home.capture" : "cockpit.rail.capture")
    .sheet(isPresented: $choosing) { WindowChooser(session: session) }
    .popover(isPresented: $managing) {
      VStack(alignment: .leading, spacing: 12) {
        Label(picture.application ?? "自动截屏", systemImage: symbol)
          .font(.headline).lineLimit(1)
        Text(picture.status.label).font(.callout).foregroundStyle(.secondary)
        if picture.active, session.phase == .recording {
          Button {
            picture.takeShot()
            managing = false
          } label: {
            Label("立即截屏", systemImage: "camera")
          }.buttonStyle(.v1Primary).disabled(!picture.status.canSave || session.sleepPause != nil)
        }
        Divider()
        HStack {
          Button(picture.active ? "更换窗口" : "重新选窗") {
            managing = false
            choose()
          }
          Spacer()
          Button(picture.active ? "停止截屏" : "知道了") {
            managing = false
            picture.stop()
          }.help("仅停止截屏，录音不受影响")
        }.buttonStyle(.borderless)
      }
      .padding(16).frame(width: 252, alignment: .leading)
    }
  }

  private var symbol: String {
    if picture.status.hasError { return "exclamationmark.triangle" }
    return picture.active ? "camera.fill" : "camera"
  }

  private var instructions: String {
    if picture.selecting { return "请在系统选择器中点选一个窗口" }
    if picture.status.hasError { return picture.status.label }
    if let application = picture.application { return application + " · " + picture.status.label }
    return "会议、网课翻页时自动截屏"
  }

  private func show() {
    if picture.selecting { picture.cancelSelection() }
    else if picture.active || picture.status.hasError { managing = true }
    else { choose() }
  }

  private func choose() {
    if #available(macOS 15.2, *), !CGPreflightScreenCaptureAccess() {
      picture.chooseOnce(session)
    } else { choosing = true }
  }
}

/// The stream owns just the latest frame. Video frames never enter SwiftUI or create a desktop window.
enum SlideFrame: Sendable {
  case waiting, image(CGImage), ended
}

@MainActor protocol SlideSource: AnyObject {
  var latest: SlideFrame { get }
  func start() async throws
  func stop() async
}

private final class PictureFrames: NSObject, SCStreamOutput, SCStreamDelegate, Sendable {
  let latest = Mutex<SlideFrame>(.waiting)
  private let context = CIContext(options: [.cacheIntermediates: false])

  func stream(_ stream: SCStream, didStopWithError error: Error) {
    latest.withLock { $0 = .ended }
  }

  func stream(_ stream: SCStream, didOutputSampleBuffer buffer: CMSampleBuffer, of type: SCStreamOutputType) {
    guard type == .screen, buffer.isValid, let pixelBuffer = buffer.imageBuffer,
      let attachments = CMSampleBufferGetSampleAttachmentsArray(buffer, createIfNecessary: false)
        as? [[SCStreamFrameInfo: Any]],
      let status = attachments.first?[.status] as? Int, status == SCFrameStatus.complete.rawValue
    else { return }
    autoreleasepool {
      let ci = CIImage(cvPixelBuffer: pixelBuffer)
      if let image = context.createCGImage(ci, from: ci.extent) {
        latest.withLock { frame in
          if case .ended = frame { return }
          frame = .image(image)
        }
      }
    }
  }
}

@MainActor private final class WindowSlideSource: SlideSource {
  private let frames = PictureFrames()
  private let stream: SCStream
  var latest: SlideFrame { frames.latest.withLock { $0 } }

  init(filter: SCContentFilter, size: CGSize) {
    let config = SCStreamConfiguration()
    let scale = min(2, 1600 / max(size.width, size.height))
    config.width = max(2, Int(size.width * scale))
    config.height = max(2, Int(size.height * scale))
    config.preservesAspectRatio = true
    // The detector samples every 650 ms. There is no high-frequency video preview.
    config.minimumFrameInterval = CMTime(value: 1, timescale: 2)
    config.queueDepth = 3
    config.showsCursor = false
    config.capturesAudio = false
    stream = SCStream(filter: filter, configuration: config, delegate: frames)
  }

  func start() async throws {
    try stream.addStreamOutput(frames, type: .screen,
      sampleHandlerQueue: DispatchQueue(label: "companion.slides", qos: .utility))
    try await stream.startCapture()
  }

  func stop() async { try? await stream.stopCapture() }
}

enum SlideCaptureStatus: Equatable {
  case idle, armed, connecting, waiting, capturing, paused, saving, saveFailed, interrupted(String)

  var label: String {
    switch self {
    case .idle: "未开启截屏"
    case .armed: "开始记录后自动截屏"
    case .connecting: "正在连接窗口…"
    case .waiting: "等待窗口画面"
    case .capturing: "正在自动截屏"
    case .paused: "截屏已暂停"
    case .saving: "正在保存截图…"
    case .saveFailed: "截图保存失败，请检查磁盘空间或重试"
    case .interrupted(let reason): reason
    }
  }

  var hasError: Bool {
    if case .interrupted = self { return true }
    return self == .saveFailed
  }

  var canSave: Bool { self == .capturing || self == .saveFailed }
}

@MainActor final class MeetingPicture: NSObject, ObservableObject {
  static let shared = MeetingPicture()
  @Published private(set) var status: SlideCaptureStatus = .idle
  @Published private(set) var application: String?
  var active: Bool { application != nil }
  let slidesDidChange = PassthroughSubject<URL, Never>()
  private var source: (any SlideSource)?
  private var scanTask: Task<Void, Never>?
  private var phaseToken: AnyCancellable?
  private var manual = false
  private var generation = UUID()
  private var usesSystemPicker = false
  private var pickerPhaseToken: AnyCancellable?

  func takeShot() { if status.canSave { manual = true } }

  @Published private(set) var selecting = false
  private weak var selectionSession: RecordingSession?

  func cancelSelection() {
    if #available(macOS 15.2, *) { finishPicking(nil) }
  }

  @available(macOS 15.2, *)
  func chooseOnce(_ session: RecordingSession) {
    guard !selecting, session.phase != .stopping else { return }
    selecting = true
    selectionSession = session
    pickerPhaseToken = session.$phase.dropFirst().sink { [weak self] phase in
      if phase == .stopping || phase == .failed || phase == .idle || phase == .completed {
        self?.cancelSelection()
      }
    }
    let picker = SCContentSharingPicker.shared
    var options = SCContentSharingPickerConfiguration()
    options.allowedPickerModes = [.singleWindow]
    options.allowsChangingSelectedContent = false
    options.excludedBundleIDs = MeetingWindowChoice.excludedBundleIDs
    picker.defaultConfiguration = options
    picker.add(self)
    picker.isActive = true
    picker.present(using: .window)
  }

  /// The prompt never captures a frame. After a successful start, resolve exactly
  /// the confirmed window again. Never substitute a different window or a whole screen.
  func link(_ match: MeetingWindowEvidence, session: RecordingSession) {
    guard !active, !selecting, session.phase == .recording,
          let directory = session.currentMeetingDirectory else { return }
    let token = generation
    Task { [weak session] in
      let content = CGPreflightScreenCaptureAccess()
        ? try? await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true) : nil
      guard let session, session.phase == .recording, session.currentMeetingDirectory == directory,
            generation == token, !active, !selecting else { return }
      guard let target = content?.windows.first(where: { $0.windowID == match.id }),
            let app = target.owningApplication, app.processID == match.pid, app.bundleIdentifier == match.bundle,
            MeetingWindowChoice(target) != nil,
            String((target.title ?? "").trimmingCharacters(in: .whitespacesAndNewlines).prefix(512)) == match.title
      else {
        interrupt("原窗口已变化，请重新选择截屏窗口", session: session)
        return
      }
      let browser = MeetingBrowsers.isBrowser(appKey: match.bundle)
      start(target, session: session, linkedPage: browser ? match : nil)
    }
  }

  func start(_ target: SCWindow, session: RecordingSession, filter: SCContentFilter? = nil,
             linkedPage: MeetingWindowEvidence? = nil) {
    guard let choice = MeetingWindowChoice(target) else { return }
    let input = WindowSlideSource(filter: filter ?? SCContentFilter(desktopIndependentWindow: target),
                                  size: choice.size)
    arm(input, application: choice.application, session: session, linkedPage: linkedPage,
        systemPicker: filter != nil)
  }

  /// A selection on the home screen only arms capture. Wait for successful recording
  /// before starting the stream, and discard the selection when this recording ends.
  func arm(_ input: any SlideSource, application: String, session: RecordingSession,
           linkedPage: MeetingWindowEvidence? = nil, systemPicker: Bool = false) {
    guard session.phase != .stopping else { return }
    stop(keepPicker: systemPicker)
    usesSystemPicker = systemPicker
    self.application = application
    source = input
    status = .armed
    phaseToken = session.$phase.dropFirst().sink { [weak self, weak session] phase in
      guard let self, let session else { return }
      switch phase {
      case .recording: begin(session, linkedPage: linkedPage)
      case .stopping, .completed, .failed, .idle: stop()
      case .starting: break
      }
    }
    if session.phase == .recording { begin(session, linkedPage: linkedPage) }
  }

  private func begin(_ session: RecordingSession, linkedPage: MeetingWindowEvidence?) {
    guard let source, scanTask == nil else { return }
    let token = generation
    status = .connecting
    scanTask = Task {
      guard !Task.isCancelled, generation == token, session.phase == .recording else { return }
      do {
        try await source.start()
      } catch {
        if generation == token { interrupt("无法连接窗口，请重新选窗", session: session) }
        return
      }
      guard token == generation else { await source.stop(); return }
      var detector = SlideChangeDetector()
      while !Task.isCancelled, token == generation {
        try? await Task.sleep(for: .milliseconds(650))
        guard !Task.isCancelled, token == generation else { return }
        if let linkedPage {
          let same = await Task.detached(priority: .utility) {
            WorkspaceMeetingWindows.sameBrowserPage(linkedPage)
          }.value
          guard !Task.isCancelled, token == generation else { return }
          if !same {
            interrupt("网页已切换，截屏已停止，录音继续", session: session)
            return
          }
        }
        let latest = source.latest
        if case .ended = latest {
          interrupt("窗口连接中断，请重新选窗", session: session)
          return
        }
        guard session.phase == .recording, session.sleepPause == nil,
              let directory = session.currentMeetingDirectory, case .image(let image) = latest else {
          manual = false
          let next: SlideCaptureStatus = session.sleepPause == nil ? .waiting : .paused
          if status != next { status = next }
          continue
        }
        let seconds = session.meetingElapsed()
        let fingerprint = await Task.detached(priority: .utility) {
          SlideChangeDetector.fingerprint(image)
        }.value
        guard !Task.isCancelled, token == generation,
              session.phase == .recording, session.currentMeetingDirectory == directory else { return }
        guard session.sleepPause == nil else { manual = false; continue }
        guard detector.shouldSave(fingerprint, at: seconds, manual: manual) else {
          if !status.canSave { status = .capturing }
          continue
        }
        manual = false
        status = .saving
        do {
          try await Task.detached(priority: .utility) {
            try MeetingSlides.save(image, at: seconds, in: directory)
          }.value
          slidesDidChange.send(directory)
          guard generation == token else { return }
          status = .capturing
        } catch {
          guard generation == token else { return }
          status = .saveFailed
        }
      }
    }
  }

  /// Capture failures are surfaced only on the in-app control, never over a shared desktop.
  private func interrupt(_ reason: String, session: RecordingSession) {
    stop()
    status = .interrupted(reason)
    phaseToken = session.$phase.dropFirst().sink { [weak self] _ in self?.stop() }
  }

  func stop(keepPicker: Bool = false) {
    generation = UUID()
    if usesSystemPicker && !keepPicker && selectionSession == nil {
      SCContentSharingPicker.shared.isActive = false
    }
    usesSystemPicker = false
    phaseToken = nil
    scanTask?.cancel()
    if let source, scanTask != nil { Task { await source.stop() } }
    scanTask = nil
    source = nil
    manual = false
    application = nil
    status = .idle
  }
}

@available(macOS 15.2, *)
extension MeetingPicture: SCContentSharingPickerObserver {
  private func finishPicking(_ filter: SCContentFilter?, failed: Bool = false) {
    guard selecting else { return }
    let session = selectionSession
    pickerPhaseToken = nil
    selectionSession = nil
    selecting = false
    let picker = SCContentSharingPicker.shared
    picker.remove(self)
    guard let session else { picker.isActive = false; return }
    if let filter, filter.style == .window, filter.includedWindows.count == 1,
       let window = filter.includedWindows.first, MeetingWindowChoice(window) != nil {
      start(window, session: session, filter: filter)
    } else {
      picker.isActive = usesSystemPicker
      if !active && (filter != nil || failed) {
        interrupt("未能锁定窗口，请重新选择单个窗口", session: session)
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
