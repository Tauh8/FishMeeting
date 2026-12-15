import AppKit
import FishMeetingCore
import FishMeetingUI
import OSLog
import Sparkle

/// 唯一更新器，负责启动检查、Sparkle 调度与退出保护。
@MainActor
final class AppUpdater: NSObject, SPUUpdaterDelegate {
  private(set) static var shared: AppUpdater?

  let model: AppUpdatesModel

  private let appCoordinator: AppCoordinator
  private let recordingSession: RecordingSession
  private let modelAssets: LocalModelAssetManager
  private let userDriver: UpdatePanelDriver
  private var updater: SPUUpdater?
  private let logger = Logger(subsystem: "com.fishmeeting.app", category: "AppUpdates")

  /// 进程内只安装一次。开发构建或未盖章的包返回 nil,不创建任何 Sparkle 对象。
  static func installIfEnabled(
    appCoordinator: AppCoordinator,
    recordingSession: RecordingSession,
    modelAssets: LocalModelAssetManager
  ) -> AppUpdater? {
    if let shared { return shared }
    #if DEBUG
      let isDebugBuild = true
    #else
      let isDebugBuild = false
    #endif
    guard
      AppUpdatePolicy.isEnabled(
        infoDictionary: Bundle.main.infoDictionary, isDebugBuild: isDebugBuild)
    else { return nil }
    let updater = AppUpdater(
      appCoordinator: appCoordinator,
      recordingSession: recordingSession,
      modelAssets: modelAssets
    )
    shared = updater
    return updater
  }

  private init(
    appCoordinator: AppCoordinator,
    recordingSession: RecordingSession,
    modelAssets: LocalModelAssetManager
  ) {
    self.appCoordinator = appCoordinator
    self.recordingSession = recordingSession
    self.modelAssets = modelAssets
    let userDriver = UpdatePanelDriver()
    self.userDriver = userDriver
    var sparkle: SPUUpdater?
    model = AppUpdatesModel(
      readAutomaticChecks: { sparkle?.automaticallyChecksForUpdates ?? false },
      writeAutomaticChecks: { sparkle?.automaticallyChecksForUpdates = $0 },
      checkForUpdates: { sparkle?.checkForUpdates() }
    )
    super.init()
    let updater = ProfileFreeUpdater(
      hostBundle: .main, applicationBundle: .main, userDriver: userDriver, delegate: self)
    sparkle = updater
    self.updater = updater
    // 不上传系统画像:用户默认值优先于 Info.plist,旧的 true 会压过 SUSendProfileInfo=false,
    // 所以启动前经受支持的属性明确写 false。
    updater.sendsSystemProfile = false
    userDriver.isBusy = { [weak self] in self?.busyState.isBusy ?? true }
    // 由小窗处理可取消的后台下载，避免 Sparkle 静默安装绕过提醒和会议保护。
    updater.automaticallyDownloadsUpdates = false
    do {
      try updater.start()
      if updater.automaticallyChecksForUpdates { updater.checkForUpdatesInBackground() }
    } catch {
      logger.error("updater start failed: \(error.localizedDescription, privacy: .public)")
    }
    model.refresh()
    FishMeetingAppDelegate.terminationGuard = { [weak self] in
      self?.terminationReply() ?? .terminateNow
    }
  }

  func checkForUpdates() {
    model.checkForUpdates()
  }

  private var busyState: AppUpdateBusyState {
    .current(
      appCoordinator: appCoordinator,
      recordingSession: recordingSession,
      modelAssets: modelAssets
    )
  }

  /// 最终退出边界:只有当前这次 quit 来自已加载 Sparkle 框架的 Updater.app 时才介入;
  /// ⌘Q、菜单栏退出和其他发送者这里一律放行,录制中是否先问一句由退出确认(`QuitConfirmation`)决定。
  private func terminationReply() -> NSApplication.TerminateReply {
    let updaterAppURL = Bundle(for: SPUUpdater.self).url(forAuxiliaryExecutable: "Updater.app")
    guard
      AppUpdateQuitOrigin.isUpdaterQuit(
        event: NSAppleEventManager.shared().currentAppleEvent, updaterAppURL: updaterAppURL)
    else { return .terminateNow }
    guard rejectIfBusy() == false else { return .terminateCancel }
    // 先按原契约提交输入框草稿(回车/失焦,结束编辑返回时已跑完),提交可能开始写盘,下一拍重读忙碌后再真正退出。
    guard AppUpdateInteraction.endEditing(in: NSApp.windows) else {
      logger.info("updater quit cancelled: an editor refused to end editing")
      return .terminateCancel
    }
    DispatchQueue.main.async { [weak self] in
      guard let self else {
        NSApp.reply(toApplicationShouldTerminate: true)
        return
      }
      let proceed = !self.rejectIfBusy()
      if proceed { self.logger.info("updater quit accepted (idle)") }
      NSApp.reply(toApplicationShouldTerminate: proceed)
    }
    return .terminateLater
  }

  /// 忙碌时记录并提示,返回 true;空闲返回 false。
  private func rejectIfBusy() -> Bool {
    let busy = busyState
    guard busy.isBusy else { return false }
    logger.info(
      "updater quit rejected: recording=\(busy.recording, privacy: .public) tasks=\(busy.postMeetingTasks, privacy: .public) models=\(busy.modelPreparation, privacy: .public) notes=\(busy.notesSaving, privacy: .public) finishing=\(busy.finishingMeeting, privacy: .public)"
    )
    AppUpdateInteraction.showInstallRejection(message: busy.quitRejectedMessage)
    return true
  }

  // MARK: - SPUUpdaterDelegate

  func allowedChannels(for updater: SPUUpdater) -> Set<String> {
    UserDefaults.standard.bool(forKey: AppUpdatePolicy.betaKey) ? ["beta"] : []
  }
}

/// R9:不在本地收集系统画像。Sparkle 2.10.0 的首次自动检查询问(`SPUUpdater.m:424`)与画像上传
/// 都经这个公开 getter 取值,默认实现会读取机型、CPU、内存与语言;返回空数组后收集函数不再执行。
/// 询问窗口的画像区域本就因 `SUEnableSystemProfiling=false` 隐藏,询问与选择不变。
final class ProfileFreeUpdater: SPUUpdater {
  override var systemProfileArray: [[String: String]] { [] }
}
