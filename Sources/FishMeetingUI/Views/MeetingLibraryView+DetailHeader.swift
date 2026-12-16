import FishMeetingCore
import SwiftUI

extension MeetingLibraryView {
  var meetingBackButton: some View {
    Button {
      if returnsToTodos { onReturnToTodos?() } else { returnToMeetingLibrary() }
    } label: { Label(returnsToTodos ? "待办" : "会议库", systemImage: "chevron.left") }
      .keyboardShortcut("[", modifiers: .command)
      .runtimeAccessibilityIdentifier(returnsToTodos ? "meeting.back-to-todos" : "meeting.back-to-library")
  }

  func detailHeader(_ item: MeetingLibraryItem) -> some View {
    VStack(alignment: .leading, spacing: 0) {
      HStack(spacing: 16) {
        meetingBackButton
        Image(systemName: "chevron.right").font(.caption2).foregroundStyle(.tertiary)
        Button {
          projectRequest = LibraryProjectRequest(meeting: item)
        } label: {
          Text(item.project ?? "选择项目").lineLimit(1).truncationMode(.middle)
            .foregroundStyle(Tokens.V1.Color.ink)
        }.help("更改项目")
        Spacer(minLength: 4)
        readerExport(item)
        withTasks(item) { rows in
          Button { toggleReader(.actions) } label: {
            HStack(spacing: 6) {
              Label("待办", systemImage: "checkmark.circle")
              let count = rows.filter { !$0.added }.count
              if count > 0 {
                Text("\(count)").font(.caption.bold()).padding(.horizontal, 6).padding(.vertical, 2)
                  .background(Color.accentColor.opacity(0.08), in: Capsule())
              }
            }
          }.foregroundStyle(readerPanel == .actions ? Color.accentColor : Tokens.V1.Color.ink2)
        }
        if assistantEnabled {
          Divider().frame(height: 18)
          Button { toggleReader(.assistant) } label: {
            Label("问助手", systemImage: "sparkles")
              .foregroundStyle(Color.indigo).padding(.horizontal, 14).padding(.vertical, 8)
              .background(Color.indigo.opacity(readerPanel == .assistant ? 0.16 : 0.07),
                          in: RoundedRectangle(cornerRadius: 10))
          }.fixedSize()
        }
        headerNextActions(item)
      }
      .font(.system(size: 13, weight: .medium)).buttonStyle(.plain)
      .foregroundStyle(Tokens.V1.Color.ink2)
      .padding(.horizontal, 26).frame(height: 58)
      Divider()
      VStack(alignment: .leading, spacing: 12) {
        EditableMeetingTitle(id: item.id, title: item.title, focus: $focusedMeetingTitleID,
          onCommit: { model.rename(item, to: $0) }).id(item.id).help(item.title)
        HStack(spacing: 20) {
          Label(item.compactStartedLabel, systemImage: "calendar")
          Label(item.compactDurationLabel, systemImage: "clock")
          let speakers = model.speakerRoster(for: item).count
          if speakers > 0 { Label("\(speakers) 位发言人", systemImage: "person.2") }
          if model.onePagerFreshnessNotice(for: item) != nil {
            Button { readerSheet = .versions } label: {
              Label("转写有更新  ›", systemImage: "clock.arrow.circlepath")
                .padding(.horizontal, 10).padding(.vertical, 4)
                .foregroundStyle(Tokens.V1.Color.warn).background(Tokens.V1.Color.warnSoft, in: Capsule())
            }.buttonStyle(.plain)
          }
          if model.onePagerFreshnessNotice(for: item) == nil && model.minutesRevisions.count > 1 {
            Button { readerSheet = .versions } label: {
              Label("版本记录", systemImage: "clock.arrow.circlepath")
            }.buttonStyle(.plain).help("对比结论与转写来源")
          }
          if let gap = item.transcriptGapNotes.first {
            Button("转写缺失 \(item.transcriptGapNotes.count) 处") {
              if case .at(let time) = gap.placement { model.jumpToTranscript(time) }
              else { model.tab = .transcript }
            }.help(gap.text)
          }
          Spacer(minLength: 0)
          if let error = model.tagError { Text(error).foregroundStyle(Tokens.V1.Color.warn) }
        }.font(.system(size: 13)).foregroundStyle(Tokens.V1.Color.ink3)
          .runtimeAccessibilityIdentifier("library.metadata-row")
      }
      .padding(.top, model.tab == .onePage ? 26 : 14)
      .padding(.bottom, 14)
      .readerMeasure()
      if model.shouldShowPipelineStrip(for: item) && !item.hasFormalMinutes {
        pipelineStrip(item)
      }
      if model.postMeetingStage(for: item).isRunning {
        HStack(spacing: Tokens.V1.Space.xs) {
          ProgressView().controlSize(.small)
          Text(model.transcriptionStatusLabel(for: item))
          Spacer()
          if model.recordingStage(for: item)?.isRunning == true {
            Button("停止转写") { model.postMeetingTasks.cancelRecordingTranscription(at: item.paths) }
              .buttonStyle(.v1Outline)
              .help("停止本机等待，已提交的音轨仍可能计费")
          }
          if let requestIDSuffix = model.livePostMeetingRequestIDSuffix(for: item) {
            Text("任务 …\(requestIDSuffix)")
              .font(Tokens.V1.Text.timecode.font)
              .foregroundStyle(Tokens.V1.Color.ink3)
              .textSelection(.enabled)
              .runtimeAccessibilityIdentifier("library.live-request-id")
          }
        }
        .font(Tokens.V1.Text.body.font)
        .padding(Tokens.V1.Space.sm)
        .background(Tokens.V1.Color.paper2, in: RoundedRectangle(cornerRadius: Tokens.V1.Radius.sm))
        .runtimeAccessibilityIdentifier("meeting.processing")
      }
      recordingStatus(item)
      if let block = model.transcriptionActions(for: item).primary?.block,
        block == .audioDeleted || block.exit != nil
      {
        TranscriptionBlockedNotice(block: block)
      }
      if model.isCleaningRemoteAudio(for: item) {
        remoteAudioCleanupInProgressNotice()
      } else if let notice = item.remoteAudioCleanupNotice {
        remoteAudioCleanupNotice(item, notice: notice)
      }
      if let note = item.sourceGoneNote {
        sourceGoneNotice(note)
      }
      if let titleError = model.titleError {
        Text(titleError)
          .font(.system(size: Tokens.V1.Text.meta.size))
          .foregroundStyle(Tokens.V1.Color.warn)
      }
    }
  }

  func meetingActionDialogs<Content: View>(_ content: Content) -> some View {
    content
    .modifier(TranscriptionConfirmationDialog(model: model, detailed: true))
    .sheet(item: $pendingEnglishRetry) { item in
      MinutesGenerationSheet(item: item, usesPlan: minutesUsesChatGPTPlan, englishRetry: true) { _, images in
        model.retryEnglishMinutes(for: item, includeSlides: images)
      }
    }
    .sheet(item: $model.pendingMinutesGeneration) { item in
      MinutesGenerationSheet(
        item: item, usesPlan: minutesUsesChatGPTPlan,
        pendingCount: minutesDialogPendingNamingCount, goNaming: goNamingFromMinutesDialog
      ) { scope, images in
        model.generateMinutes(for: item, scope: scope, includeSlides: images)
      }
    }
  }

  /// 右上角只放两样:一颗 ⋯ 收全部低频与重做入口,外加一颗**只在真有事要做时才出现**的主按钮。
  ///
  /// 原来「生成纪要」是钉死的主按钮,等于假设你每次打开都要生成纪要;已经有纪要的场次
  /// 点开还杵着一颗主按钮(owner 2026-09-20:「已经有纪要的时候我就不会去生成纪要」)。
  /// 显性按钮的含义只有一个——**这场会还差一件事,点它就做掉**;全齐了就不该有按钮。
  /// 这条和 F2 v3 第 5 条(列表行「有下一步动作就是按钮,否则一枚状态字形」)同源,
  /// 两边共用同一个 `pipelineState.nextAction`,不各说各话。
  ///
  private func headerNextActions(_ item: MeetingLibraryItem) -> some View {
    let state = model.pipelineState(for: item)
    let actions = model.transcriptionActions(for: item)
    let cleaningRemoteAudio = model.isCleaningRemoteAudio(for: item)
    return HStack(spacing: Tokens.V1.Space.xs) {
      Menu {
        // 转写动作全部来自单场投影(票 07),与首页、会议库状态浮层同一份。
        ForEach(actions.menu, id: \.action) { option in
          Button(menuTitle(option, cleaningRemoteAudio: cleaningRemoteAudio)) {
            model.request(option, for: item)
          }
          .disabled(!model.canStart(option, for: item))
          .help(cleaningRemoteAudio ? "正在清理云端临时录音，完成后即可重新精转" : option.block?.text ?? "")
          .runtimeAccessibilityIdentifier("library.transcription-menu.\(option.probeKey)")
          if let exit = option.block?.exit {
            transcriptionExitButton(exit)
          }
        }
        Button("重新生成纪要…") { model.pendingMinutesGeneration = item }
          .disabled(!model.canGenerateMinutes(for: item) || model.minutesGenerationStage(for: item).isRunning)
        Divider()
        if !model.minutesRevisions.isEmpty || model.onePagerFreshnessNotice(for: item) != nil {
          Button("版本与来源…") { readerSheet = .versions }
        }
        if item.project != nil { Button("项目纪要模板…") { readerSheet = .template } }
        if !MeetingLogEntry.entries(for: item).isEmpty {
          Button("会议日志…") { readerSheet = .log }
        }
        Button("在 Finder 中显示") {
          NSWorkspace.shared.activateFileViewerSelecting([item.paths.directory])
        }
        exportMeetingDiagnosticsMenu(item)
        Divider()
        Button("处理信息…") { processingInfoMeeting = item }
          .runtimeAccessibilityIdentifier("library.processing-info.open")
      } label: { Image(systemName: "ellipsis") }
      .menuStyle(.borderlessButton)
      .menuIndicator(.hidden)
      .fixedSize()
      .accessibilityLabel("更多会议操作")
      .runtimeAccessibilityIdentifier("library.more")
      headerPrimaryAction(item, state, actions)
    }
    .font(Tokens.V1.Text.label.font)
  }

  private func menuTitle(_ option: TranscriptionActionOption, cleaningRemoteAudio: Bool) -> String {
    if cleaningRemoteAudio, option.action.isCloud {
      return "\(option.action.primaryTitle)（正在清理云端临时录音）"
    }
    guard let block = option.block else { return option.action.menuTitle }
    return "\(option.action.primaryTitle)（\(block.text)）"
  }

  @ViewBuilder
  func transcriptionExitButton(_ exit: TranscriptionActionBlock.Exit) -> some View {
    switch exit {
    case .openSettings:
      Button("去设置") { openStorageSettings?() }
        .disabled(openStorageSettings == nil)
    case .recheck:
      Button("重新检查") { recheckCloudTranscription?() }
        .disabled(recheckCloudTranscription == nil)
    }
  }

  @ViewBuilder
  private func headerPrimaryAction(
    _ item: MeetingLibraryItem, _ state: MeetingPipelineState, _ actions: TranscriptionActions
  ) -> some View {
    if let primary = actions.primary {
      // 转写这一步还没完成(含待恢复任务):主按钮由单场投影决定。
      Button(primary.action.primaryTitle) { model.request(primary, for: item) }
        .buttonStyle(.v1Primary)
        .disabled(!model.canStart(primary, for: item))
        .help(
          model.isCleaningRemoteAudio(for: item)
            ? "正在清理云端临时录音，完成后即可重新精转" : primary.block?.text ?? ""
        )
        .runtimeAccessibilityIdentifier("library.transcription-primary.\(primary.probeKey)")
    } else {
      switch state.nextAction {
      case .generateMinutes, .regenerateMinutes:
        // 上一次生成失败,这确实还是「还差一件事」,不是重做。
        Button(state.nextAction == .generateMinutes ? "生成纪要" : "重新生成纪要") {
          model.pendingMinutesGeneration = item
        }
        .buttonStyle(.v1Primary)
        .disabled(!model.canGenerateMinutes(for: item))
        .help(model.minutesBlockedReason(for: item) ?? "")
        .runtimeAccessibilityIdentifier("library.generate-minutes")
      case .retryTranscription, .none:
        EmptyView()
      }
    }
  }

  func pipelineStrip(_ item: MeetingLibraryItem) -> some View {
    let pipeline = model.pipelineState(for: item)
    return HStack(spacing: Tokens.V1.Space.xs) {
      pipelineStep(
        label: "转写",
        key: "transcription",
        progress: pipeline.transcription,
        help: model.transcriptionStatusLabel(for: item)
      )
      pipelineChevron
      pipelineStep(
        label: "纪要",
        key: "minutes",
        progress: pipeline.minutes,
        help: nil
      )
      // 完整性那一格 2026-12-09 去掉(capture-source-exit 票 04 第二轮):带只说精转和纪要。
    }
    .padding(.top, Tokens.V1.Space.s3xs)
    .accessibilityElement(children: .contain)
    .runtimeAccessibilityIdentifier("library.detail.pipeline")
  }

  private var pipelineChevron: some View {
    Image(systemName: "chevron.right")
      .font(.system(size: Tokens.V1.Text.micro.size, weight: .semibold))
      .foregroundStyle(Tokens.V1.Color.ink4)
      .accessibilityHidden(true)
  }

  @ViewBuilder
  private func pipelineStep(
    label: String,
    key: String,
    progress: MeetingArtifactProgress,
    help: String?
  ) -> some View {
    HStack(spacing: Tokens.V1.Space.s3xs) {
      if progress == .inProgress {
        BreathingDots()
      } else {
        Circle()
          .fill(pipelineColor(progress))
          .frame(width: Tokens.V1.Space.s2xs, height: Tokens.V1.Space.s2xs)
      }
      Text(label)
        .font(.system(size: Tokens.V1.Text.meta.size, weight: .semibold))
        .foregroundStyle(pipelineColor(progress))
    }
    .accessibilityElement(children: .combine)
    .accessibilityLabel("\(label):\(pipelineStateLabel(progress))")
    .help(help ?? "\(label)·\(pipelineStateLabel(progress))")
    .runtimeAccessibilityIdentifier("library.detail.pipeline.\(key)-\(progress.rawValue)")
  }

  private func pipelineColor(_ progress: MeetingArtifactProgress) -> Color {
    switch progress {
    case .completed: return Tokens.V1.Color.ok
    case .inProgress: return Tokens.V1.Color.accent
    case .failed: return Tokens.V1.Color.warn
    case .notStarted: return Tokens.V1.Color.ink3
    }
  }

  private func pipelineStateLabel(_ progress: MeetingArtifactProgress) -> String {
    switch progress {
    case .completed: return "完成"
    case .inProgress: return "进行中"
    case .failed: return "失败"
    case .notStarted: return "未做"
    }
  }

  /// 应用中途退出后改录全部系统声音，转写里可能出现其他声音。
  func sourceGoneNotice(_ note: String) -> some View {
    NoticeShell(level: .hint, systemImage: "speaker.wave.2", text: note) { EmptyView() }
      .runtimeAccessibilityIdentifier("library.source-gone")
  }

  /// 云端临时录音正在清理中（票 03 第 4 项）：明确说明「重新精转」为什么暂不可用。
  func remoteAudioCleanupInProgressNotice() -> some View {
    NoticeShell(
      level: .hint,
      systemImage: "icloud",
      text: "正在清理云端临时录音，完成前暂不能重新精转。"
    ) {
      Button("清理中…") {}
        .buttonStyle(.v1Outline)
        .disabled(true)
        .runtimeAccessibilityIdentifier("library.remote-cleanup.cleaning-status")
    }
    .runtimeAccessibilityIdentifier("library.remote-cleanup.cleaning")
  }

  /// 云端临时录音还没删掉(#257,2026-12-03;票 03 补齐可用性一致与「知道了」出口):
  /// 中性一行,删完自己消失。先判当前存储是否可读再定按钮名与动作,不再用「现在重试」打开设置;
  /// 右端附安静按钮「知道了」,点后持久化收起本场提示且保留账本。见设计系统 README「提示」。
  func remoteAudioCleanupNotice(
    _ item: MeetingLibraryItem, notice: RemoteAudioCleanupNotice
  ) -> some View {
    let storageAvailable = model.isRemoteCleanupStorageAvailable
    let action = notice.action(storageAvailable: storageAvailable)
    let text = notice.text(storageAvailable: storageAvailable)
    let actionTitle = notice.actionTitle(storageAvailable: storageAvailable)
    let probeKey =
      notice.reason == .willRetry && !storageAvailable
      ? "storage-unavailable"
      : notice.reason.probeKey
    return NoticeShell(level: .hint, systemImage: "icloud", text: text) {
      switch action {
      case .retryNow:
        Button(actionTitle) {
          _ = model.retryRemoteAudioCleanup(for: item)
        }
        .buttonStyle(.v1Outline)
        .disabled(!model.canRetryRemoteAudioCleanup(for: item))
        .runtimeAccessibilityIdentifier("library.remote-cleanup.retry")
      case .openSettings:
        Button(actionTitle) { openStorageSettings?() }
          .buttonStyle(.v1Outline)
          .disabled(openStorageSettings == nil)
          .runtimeAccessibilityIdentifier("library.remote-cleanup.settings")
      }
      Button("知道了") {
        model.dismissRemoteAudioCleanupNotice(for: item)
      }
      .buttonStyle(.v1Quiet)
      .runtimeAccessibilityIdentifier("library.remote-cleanup.dismiss")
    }
    .runtimeAccessibilityIdentifier("library.remote-cleanup.\(probeKey)")
  }

  /// 会后处理失败(B2,2026-10-08):一行写原因,描边「重新精转…」,安静「处理建议」展开
  /// 几步处理办法与原始失败文字(带 logid,可选中复制)。见设计系统 README「提示」。
  func postMeetingFailureNotice(
    _ item: MeetingLibraryItem, advice: PostMeetingFailureAdvice
  ) -> some View {
    let expanded = expandedFailureAdviceID == item.id
    // 失败行的描边按钮是这场此刻真正能做的转写动作(主按钮或 ⋯ 里第一项,同一份投影)。
    let actions = model.transcriptionActions(for: item)
    let retry = actions.primary ?? actions.menu.first
    return VStack(alignment: .leading, spacing: Tokens.V1.Space.xs) {
      HStack(spacing: Tokens.V1.Space.xs) {
        Image(systemName: "exclamationmark.triangle")
        // M27:云端升级失败而原转写仍可用,不说「转写失败」。
        Text(
          model.isCloudUpgradeFailureWithUsableTranscript(item)
            ? "云端精转失败，原转写仍可用。" : "会后处理未完成 · \(advice.message)"
        )
          .fixedSize(horizontal: false, vertical: true)
          .runtimeAccessibilityIdentifier(
            model.isCloudUpgradeFailureWithUsableTranscript(item)
              ? "meeting.failure.cloud-upgrade-usable" : "meeting.failure.text")
        Spacer(minLength: Tokens.V1.Space.xs)
        if let retry {
          Button(retry.needsBillingConfirmation ? retry.action.menuTitle : retry.action.primaryTitle) {
            model.request(retry, for: item)
          }
          .buttonStyle(.v1Outline)
          .disabled(!model.canStart(retry, for: item))
          .runtimeAccessibilityIdentifier("meeting.failure.retry")
        }
        Button(expanded ? "收起建议" : "处理建议") {
          expandedFailureAdviceID = expanded ? nil : item.id
        }
        .buttonStyle(.v1Quiet)
        .runtimeAccessibilityIdentifier("meeting.failure.advice")
      }
      .foregroundStyle(Tokens.V1.Color.warn)
      if expanded {
        VStack(alignment: .leading, spacing: Tokens.V1.Space.xs) {
          ForEach(advice.steps, id: \.self) {
            Text($0).fixedSize(horizontal: false, vertical: true)
          }
          if advice.cause != nil {
            Text("原始信息：\(advice.reason)")
              .font(Tokens.V1.Text.meta.font)
              .foregroundStyle(Tokens.V1.Color.ink3)
              .textSelection(.enabled)
              .fixedSize(horizontal: false, vertical: true)
          }
        }
        .foregroundStyle(Tokens.V1.Color.ink)
        .runtimeAccessibilityIdentifier("meeting.failure.advice.steps")
      }
    }
    .font(Tokens.V1.Text.body.font)
    .padding(Tokens.V1.Space.sm)
    .background(Tokens.V1.Color.warnSoft, in: RoundedRectangle(cornerRadius: Tokens.V1.Radius.sm))
    .runtimeAccessibilityIdentifier("library.failure-reason")
  }
}

/// 模型事实只从这场会的用量快照读取，不以当前设置补齐历史空值。
public struct MeetingProcessingInfoView: View {
  private let item: MeetingLibraryItem
  @Environment(\.dismiss) private var dismiss

  public init(item: MeetingLibraryItem) { self.item = item }

  public var body: some View {
    VStack(alignment: .leading, spacing: Tokens.V1.Space.md) {
      Text("处理信息").font(Tokens.V1.Text.heading.font)
      Text(item.title)
        .font(Tokens.V1.Text.meta.font)
        .foregroundStyle(Tokens.V1.Color.ink3)
        .fixedSize(horizontal: false, vertical: true)
      // 会中速记(Pro 模式 PR-10):只读本场散会时写下的记录,之后改开关、重新精转都不变。
      modelRow("会中速记", value: item.liveTranscriberDisplayName, id: "library.live-asr-model")
      modelRow("转写模型", value: item.transcriptModelDisplayName, id: "library.asr-model")
      modelRow("纪要模型", value: item.minutesLLMModelName, id: "library.minutes-model")
      HStack {
        Spacer()
        Button("完成") { dismiss() }
          .buttonStyle(.v1Outline)
          .keyboardShortcut(.defaultAction)
      }
    }
    .padding(Tokens.V1.Space.lg)
    .frame(
      idealWidth: Tokens.V1.Size.settingsForm, maxWidth: Tokens.V1.Size.settingsForm,
      alignment: .leading
    )
    .foregroundStyle(Tokens.V1.Color.ink)
    .background(Tokens.V1.Color.paper)
    .runtimeAccessibilityIdentifier("library.processing-info")
  }

  private func modelRow(_ title: String, value: String?, id: String) -> some View {
    VStack(alignment: .leading, spacing: Tokens.V1.Space.s2xs) {
      Text(title).font(Tokens.V1.Text.meta.font).foregroundStyle(Tokens.V1.Color.ink3)
      if let value {
        Text(value)
          .font(Tokens.V1.Text.body.font)
          .textSelection(.enabled)
          .fixedSize(horizontal: false, vertical: true)
          .runtimeAccessibilityIdentifier(id)
      } else {
        Text("暂无用量记录")
          .font(Tokens.V1.Text.body.font)
          .foregroundStyle(Tokens.V1.Color.ink3)
          .runtimeAccessibilityIdentifier(id + ".empty")
      }
    }
    .frame(maxWidth: .infinity, alignment: .leading)
  }
}

extension RemoteAudioCleanupNotice.Reason {
  /// 验证探针按原因区分三种说法。
  fileprivate var probeKey: String {
    switch self {
    case .willRetry: return "will-retry"
    case .credentials: return "credentials"
    case .previousStorage: return "previous-storage"
    }
  }
}

private struct OpenStorageSettingsKey: EnvironmentKey {
  static let defaultValue: (@MainActor @Sendable () -> Void)? = nil
}

extension EnvironmentValues {
  /// 会议页「去设置」:打开「设置 › 模型与服务」,对象存储在那一页。主窗注入。
  public var openStorageSettings: (@MainActor @Sendable () -> Void)? {
    get { self[OpenStorageSettingsKey.self] }
    set { self[OpenStorageSettingsKey.self] = newValue }
  }
}
