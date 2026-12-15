import AppKit
import FishMeetingUI
import Sparkle
import SwiftUI

/// A non-activating surface shared by manual and scheduled checks.
@MainActor
final class UpdatePanelDriver: NSObject, SPUUserDriver {
  var isBusy: () -> Bool = { false }
  private var panel: NSPanel?
  private let card = UpdateCardModel()
  private var visibleSession = false
  private var version = ""
  private var build = ""
  private var expected: UInt64 = 0
  private var received: UInt64 = 0
  private enum Intent { case ask, now, onQuit }
  private var intent: Intent = .ask
  private typealias Action = (String, () -> Void)

  private func present(_ title: String, _ message: String, _ actions: [Action] = [],
                       progress: Double? = nil) {
    card.title = title
    card.message = message
    card.progress = progress
    card.actions = actions
    visibleSession = true
    let screen = NSApp.mainWindow?.screen ?? NSScreen.main ?? NSScreen.screens.first
    guard let frame = screen?.visibleFrame else { return }
    if panel == nil {
      let window = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel],
                           backing: .buffered, defer: false)
      window.isReleasedWhenClosed = false
      window.isFloatingPanel = true
      window.level = .floating
      window.becomesKeyOnlyIfNeeded = true
      window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient, .ignoresCycle]
      window.hidesOnDeactivate = false
      window.isOpaque = false
      window.backgroundColor = .clear
      window.hasShadow = true
      window.title = "FishMeeting 更新"
      window.contentView = NSHostingView(rootView: UpdateCard(model: card))
      panel = window
    }
    guard let panel else { return }
    let size = UpdateCard.size
    panel.setFrame(NSRect(x: frame.maxX - size.width - 22, y: frame.minY + 22,
                          width: size.width, height: size.height), display: true)
    panel.orderFrontRegardless()
  }

  func show(_ request: SPUUpdatePermissionRequest, reply: @escaping (SUUpdatePermissionResponse) -> Void) {
    let respond: (Bool) -> Void = {
      reply(SUUpdatePermissionResponse(automaticUpdateChecks: $0, sendSystemProfile: false))
    }
    present("自动检查更新", "启动时和每小时检查一次，不发送系统画像。", [
      ("暂不开启", { respond(false) }), ("开启", { respond(true) })
    ])
  }

  func showUserInitiatedUpdateCheck(cancellation: @escaping () -> Void) {
    present("正在检查更新", "正在获取并验证版本信息…", [("取消", cancellation)], progress: -1)
  }

  func showUpdateFound(with item: SUAppcastItem, state: SPUUserUpdateState,
                       reply: @escaping (SPUUserUpdateChoice) -> Void) {
    build = item.versionString
    version = item.displayVersionString
    expected = item.contentLength
    let staged = state.stage == .installing
    if (!state.userInitiated && staged) ||
        AppUpdatePolicy.shouldDefer(build: build, manual: state.userInitiated) {
      reply(.dismiss)
      return
    }
    if item.isInformationOnlyUpdate {
      present("FishMeeting \(version)", "请前往 GitHub Releases 查看更新说明。", [
        ("知道了", { reply(.dismiss) })
      ])
      return
    }
    intent = .ask
    if !state.userInitiated && !isBusy() && !staged &&
        UserDefaults.standard.bool(forKey: AppUpdatePolicy.downloadKey) {
      reply(.install)
      return
    }
    var actions: [Action] = []
    if !staged {
      actions.append(("明天提醒", { [build] in
        AppUpdatePolicy.remindTomorrow(build: build)
        reply(.dismiss)
      }))
    }
    actions.append(("退出时安装", { [weak self] in
      self?.intent = .onQuit
      reply(staged ? .dismiss : .install)
    }))
    if !isBusy() {
      actions.append(("立即更新", { [weak self] in
        self?.intent = .now
        reply(.install)
      }))
    }
    let message = staged ? "已准备好，退出后将自动安装。" :
      (isBusy() ? "会议任务进行中，可先下载，退出后再安装。" : "立即更新将下载、验证并重新打开 FishMeeting。")
    present("发现新版本 \(version)", message, actions)
  }

  func showDownloadInitiated(cancellation: @escaping () -> Void) {
    received = 0
    present("正在下载 \(version)", intent == .onQuit ? "下载完成后将在退出时安装。" : "可继续使用 FishMeeting。",
            [("取消下载", cancellation)], progress: -1)
  }

  func showDownloadDidReceiveExpectedContentLength(_ expectedContentLength: UInt64) {
    expected = expectedContentLength
  }

  func showDownloadDidReceiveData(ofLength length: UInt64) {
    received += length
    guard expected > 0 else { return }
    let value = min(1, Double(received) / Double(expected))
    if Int((card.progress ?? -1) * 100) != Int(value * 100) {
      card.progress = value
    }
  }

  func showDownloadDidStartExtractingUpdate() {
    present("正在准备 \(version)", "正在验证并解压更新…", progress: -1)
  }

  func showExtractionReceivedProgress(_ progress: Double) { card.progress = progress }

  func showReady(toInstallAndRelaunch reply: @escaping (SPUUserUpdateChoice) -> Void) {
    if intent == .onQuit { reply(.dismiss); return }
    if intent == .now && !isBusy() { reply(.install); return }
    var actions: [Action] = [
      ("明天提醒", { [build] in
        AppUpdatePolicy.remindTomorrow(build: build)
        // At this stage .skip cancels staging without skipping the version.
        reply(.skip)
      }),
      ("退出时安装", { reply(.dismiss) })
    ]
    if !isBusy() { actions.append(("立即更新", { reply(.install) })) }
    present("已准备好 \(version)", isBusy() ? "会议任务进行中，退出后即可安装。" :
            "更新已通过验证，立即更新会重新打开应用。", actions)
  }

  func showInstallingUpdate(withApplicationTerminated terminated: Bool,
                            retryTerminatingApplication: @escaping () -> Void) {
    if terminated { panel?.orderOut(nil); return }
    present("正在安装 \(version)", "正在等待 FishMeeting 安全退出。", [
      ("重试", retryTerminatingApplication)
    ])
  }

  func showUpdateNotFoundWithError(_ error: Error, acknowledgement: @escaping () -> Void) {
    guard visibleSession else { acknowledgement(); return }
    present("没有可用更新", (error as NSError).localizedRecoverySuggestion ?? "你已在使用最新可用版本。",
            [("完成", acknowledgement)])
  }

  func showUpdaterError(_ error: Error, acknowledgement: @escaping () -> Void) {
    guard visibleSession else { acknowledgement(); return }
    present("无法完成更新", error.localizedDescription, [("关闭", acknowledgement)])
  }

  func showUpdateInFocus() {
    visibleSession = true
    if !card.title.isEmpty { present(card.title, card.message, card.actions, progress: card.progress) }
  }

  func showUpdateInstalledAndRelaunched(_ relaunched: Bool, acknowledgement: @escaping () -> Void) {
    acknowledgement()
  }

  // Release notes live on GitHub. Never render remote HTML inside the panel.
  func showUpdateReleaseNotes(with downloadData: SPUDownloadData) {}
  func showUpdateReleaseNotesFailedToDownloadWithError(_ error: Error) {}

  func dismissUpdateInstallation() {
    card.actions.removeAll()
    card.title = ""
    panel?.orderOut(nil)
    visibleSession = false
    intent = .ask
    expected = 0
    received = 0
  }
}

@MainActor
private final class UpdateCardModel: ObservableObject {
  @Published var title = ""
  @Published var message = ""
  @Published var progress: Double?
  @Published var actions: [(String, () -> Void)] = []
  func choose(_ index: Int) {
    guard actions.indices.contains(index) else { return }
    let perform = actions[index].1
    actions.removeAll()
    perform()
  }
}

private struct UpdateCard: View {
  static let size = NSSize(width: 366, height: 200)
  @ObservedObject var model: UpdateCardModel

  var body: some View {
    VStack(alignment: .leading, spacing: 13) {
      HStack(spacing: 11) {
        Image(nsImage: NSApp.applicationIconImage)
          .resizable().frame(width: 48, height: 48)
        VStack(alignment: .leading, spacing: 3) {
          Text("FishMeeting").font(.caption.weight(.medium)).foregroundStyle(.secondary)
          Text(model.title).font(.system(size: 15, weight: .semibold)).lineLimit(1)
        }
        Spacer()
        if let progress = model.progress, progress >= 0 {
          Text(progress, format: .percent.precision(.fractionLength(0)))
            .foregroundStyle(.secondary).monospacedDigit()
        }
      }
      Text(model.message).font(.system(size: 13)).foregroundStyle(.secondary)
        .lineLimit(2).frame(height: 36, alignment: .topLeading).help(model.message)
      if let progress = model.progress, progress >= 0 {
        ProgressView(value: progress).progressViewStyle(.linear)
      } else if model.progress != nil {
        ProgressView().progressViewStyle(.linear)
      }
      HStack(spacing: 10) {
        Spacer()
        ForEach(model.actions.indices, id: \.self) { index in
          Button {
            model.choose(index)
          } label: {
            Text(model.actions[index].0)
              .font(.system(size: 12, weight: .medium))
              .padding(.horizontal, 10).frame(height: 30)
              .foregroundStyle(index == model.actions.count - 1 ? Color.white : Color.primary)
              .background(index == model.actions.count - 1 ? Color.blue : Color.secondary.opacity(0.10),
                          in: Capsule())
              .contentShape(Capsule())
          }.buttonStyle(.plain)
        }
      }.frame(height: 30)
    }
    .padding(18).frame(width: Self.size.width, height: Self.size.height)
    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 22))
    .overlay(RoundedRectangle(cornerRadius: 22).stroke(.primary.opacity(0.09)))
  }
}
