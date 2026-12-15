import AppKit
import FishMeetingCore
import SwiftUI
import UniformTypeIdentifiers

/// 设置内容区顶部的三个分段。
public enum SettingsSection: String, CaseIterable, Identifiable {
  case general
  case providers
  case nameAlert

  public var id: String { rawValue }

  /// public:截图装置按页签命名输出文件。
  public var title: String {
    switch self {
    case .providers: return "模型与服务"
    case .general: return "通用"
    case .nameAlert: return "点名提醒"
    }
  }
}

/// 「渠道管理」只承载需要维护连接信息的供应商。过滤只作用于 UI 呈现，
/// 不删除本地渠道，也不改任何角色选择。
public enum ConnectionManagedProviderPresentation {
  public static func descriptors(in registry: ProviderRegistry) -> [ProviderDescriptor] {
    // 需要维护连接或认证的供应商(API Key 与 ChatGPT 账户);本地引擎不进渠道管理。
    registry.providers.filter { $0.authentication != .none && $0.supportedRoles.contains(where: \.isLLMRole) }
  }

  public static func providerIDs(in registry: ProviderRegistry) -> [String] {
    descriptors(in: registry).map(\.id)
  }

  public static func channels(
    in channels: [ProviderChannel],
    registry: ProviderRegistry
  ) -> [ProviderChannel] {
    let providerIDs = Set(providerIDs(in: registry))
    return channels.filter { providerIDs.contains($0.providerID) }
  }
}

/// 会中转写引擎可直接选择，云端速记的密钥在同一张卡里配置。
public enum LiveTranscriberProviderPresentation {
  public static func descriptors(in registry: ProviderRegistry) -> [ProviderDescriptor] {
    registry.providers(for: .liveTranscriber)
  }

  public static func providerIDs(in registry: ProviderRegistry) -> [String] {
    descriptors(in: registry).map(\.id)
  }
}

public struct ProviderChannelPurposeLabel: Identifiable, Equatable {
  public enum Kind: String {
    case asr
    case llm
  }

  public let kind: Kind
  public let text: String
  public var id: String { kind.rawValue }
}

/// 渠道名称由用户决定；用途标签从能力角色派生，避免两条 OpenAI 兼容渠道看起来同义。
public enum ProviderChannelPurpose {
  public static func labels(for roles: Set<ProviderRole>) -> [ProviderChannelPurposeLabel] {
    let asrRoles = roles.filter { !$0.isLLMRole }.sorted { $0.rawValue < $1.rawValue }
    let llmRoles = roles.filter(\.isLLMRole).sorted { $0.rawValue < $1.rawValue }
    var labels: [ProviderChannelPurposeLabel] = []
    if !asrRoles.isEmpty {
      labels.append(
        ProviderChannelPurposeLabel(
          kind: .asr,
          text: "语音识别 · \(asrRoles.map(\.displayName).joined(separator: " / "))"
        )
      )
    }
    if !llmRoles.isEmpty {
      labels.append(
        ProviderChannelPurposeLabel(
          kind: .llm,
          text: "大模型 · \(llmRoles.map(\.displayName).joined(separator: " / "))"
        )
      )
    }
    return labels
  }
}

/// Pick models by task. Provider credentials and speech controls have separate destinations.
public struct ProviderSettingsView: View {
  let registry: ProviderRegistry
  @ObservedObject var settingsStore: ProviderSettingsStore
  @ObservedObject var modelAssetManager: LocalModelAssetManager
  private let injectedDigest: (any StoredSecretDigest)?
  @State private var summary: ProviderSettingsStore.SettingsKeySummary?
  @State private var checkingKeys = true
  @State private var requestingKeys = false
  @State private var keyFailure: String?
  @State private var voiceRevision = 0
  private var secretDigest: any StoredSecretDigest {
    injectedDigest ?? SettingsKeyDigest(summary: summary)
  }
  let nameAlertPreferences: NameAlertPreferencesStore?
  let meetingDetectionPreferences: MeetingDetectionPreferencesStore?
  let displayTimeZone: DisplayTimeZone?
  let appUpdates: AppUpdatesModel?
  let meetingStore: MeetingStore?
  let postMeetingTasks: PostMeetingTaskCoordinator?
  /// 录音中(开始中、记录中、结束中)本机模型不能下载或删除;工作台按录制会话传入。
  let isRecording: Bool
  let onDone: (() -> Void)?

  @Environment(\.dismiss) private var dismiss
  @State private var localSection: SettingsSection = .general
  /// 工作台持有本次运行的设置分区，有它时读写它;
  /// 没有时(截图装置等)退回本地状态。
  private let externalSection: Binding<SettingsSection>?
  private var section: SettingsSection {
    get { externalSection?.wrappedValue ?? localSection }
    nonmutating set {
      if let externalSection {
        externalSection.wrappedValue = newValue
      } else {
        localSection = newValue
      }
    }
  }
  private let recoveryRequest: Binding<RecoverySettingsRequest?>?
  @State private var recoveryDestination: RecoverySettingsDestination?
  @State private var channelEditorRequest: ChannelEditorRequest?
  /// 会议助手只在功能开启后显示。
  @AppStorage(MeetingQASettings.defaultsKey) private var meetingQAEnabled = true

  /// - Parameter secretDigest: 「这把 key 存了吗、末四位多少」的来源。
  ///   默认后台无交互获取尾号。验证程序注入 InMemorySecretDigest 跳过读取。
  public init(
    registry: ProviderRegistry,
    settingsStore: ProviderSettingsStore,
    modelAssetManager: LocalModelAssetManager,
    secretDigest: (any StoredSecretDigest)? = nil,
    nameAlertPreferences: NameAlertPreferencesStore? = nil,
    meetingDetectionPreferences: MeetingDetectionPreferencesStore? = nil,
    displayTimeZone: DisplayTimeZone? = nil,
    appUpdates: AppUpdatesModel? = nil,
    meetingStore: MeetingStore? = nil,
    postMeetingTasks: PostMeetingTaskCoordinator? = nil,
    initialSection: SettingsSection = .general,
    section: Binding<SettingsSection>? = nil,
    recoveryRequest: Binding<RecoverySettingsRequest?>? = nil,
    isRecording: Bool = false,
    /// 壳里的一页用它回上一页;仍以弹窗出现时留空,走 `dismiss`。
    onDone: (() -> Void)? = nil
  ) {
    self.onDone = onDone
    self.isRecording = isRecording
    _localSection = State(initialValue: initialSection)
    externalSection = section
    self.recoveryRequest = recoveryRequest
    self.nameAlertPreferences = nameAlertPreferences
    self.meetingDetectionPreferences = meetingDetectionPreferences
    self.displayTimeZone = displayTimeZone
    self.appUpdates = appUpdates
    self.meetingStore = meetingStore
    self.postMeetingTasks = postMeetingTasks
    self.registry = registry
    self.settingsStore = settingsStore
    self.modelAssetManager = modelAssetManager
    self.injectedDigest = secretDigest
  }

  static var buildLabel: String {
    let info = Bundle.main.infoDictionary
    guard let version = info?["CFBundleShortVersionString"] as? String,
      let build = info?["CFBundleVersion"] as? String
    else { return "本地构建" }
    return "v\(version) · \(build)"
  }

  public var body: some View {
    // 顶栏只标页名；分段切换与三段表单沿同一居中列。
    VStack(spacing: .zero) {
      pageBar
      sectionTabs
      Group {
        switch section {
        case .providers:
          providerPane
        case .general:
          GeneralSettingsPane(
            settingsStore: settingsStore, nameAlertPreferences: nameAlertPreferences,
            appUpdates: appUpdates, displayTimeZone: displayTimeZone,
            meetingDetection: meetingDetectionPreferences)
        case .nameAlert:
          if let nameAlertPreferences {
            NameAlertSettingsPane(preferences: nameAlertPreferences)
          }
        }
      }
      .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
    .background(Tokens.V1.Color.paper)
    // Esc 回到进来之前那一页——「完成」按钮拿掉后留一个键盘出口(输入框里的 Esc 先由输入框处理)。
    .onExitCommand { onDone?() }
    .onAppear { consumeRecoveryRequest() }
    .onChange(of: recoveryRequest?.wrappedValue?.id) { _, _ in consumeRecoveryRequest() }
    .sheet(item: $channelEditorRequest) { request in
      ChannelEditorView(
        request: request, registry: registry, settingsStore: settingsStore, secretDigest: secretDigest,
        requestingAccess: requestingKeys || checkingKeys, keyFailure: keyFailure,
        requestAccess: { Task { await reloadKeys(authorize: true) } }
      )
    }
  }

  private struct KeyRefresh: Equatable {
    let configuration: ProviderConfiguration
    let revision: Int
    let voiceRevision: Int
  }

  private func reloadKeys(authorize: Bool) async {
    guard injectedDigest == nil, !requestingKeys else { return }
    requestingKeys = authorize
    defer { if authorize { requestingKeys = false } }
    do {
      let result = try await settingsStore.settingsKeySummary(requestAccess: authorize)
      guard !Task.isCancelled, authorize || !requestingKeys else { return }
      summary = result
      keyFailure = nil
    } catch {
      guard !Task.isCancelled, authorize || !requestingKeys else { return }
      summary = nil
      if let error = error as? KeychainError, case .unexpectedStatus = error {
        keyFailure = authorize ? "暂时无法读取密钥。请在系统弹窗中允许访问。" : nil
      } else {
        keyFailure = "无法读取密钥记录，原有数据已保留。"
      }
    }
    checkingKeys = false
  }

  private var keyAccessRow: some View {
    HStack(spacing: 12) {
      Image(systemName: "lock.shield").foregroundStyle(Tokens.V1.Color.accent)
      Text(checkingKeys ? "正在检查密钥状态…" :
        (keyFailure ?? "允许访问钥匙串后，可使用已保存的密钥。"))
        .font(.system(size: 13)).foregroundStyle(Tokens.V1.Color.ink2)
        .fixedSize(horizontal: false, vertical: true)
      Spacer(minLength: 4)
      if !checkingKeys {
        Button(requestingKeys ? "等待授权…" : "允许访问") {
          Task { await reloadKeys(authorize: true) }
        }.buttonStyle(.v1Outline).disabled(requestingKeys)
      }
    }
    .padding(13).background(Tokens.V1.Color.accentSoft, in: RoundedRectangle(cornerRadius: 10))
  }

  private var sectionTabs: some View {
    GeometryReader { geometry in
      V1SegmentedPicker(
        "设置分区", selection: Binding(get: { section }, set: { section = $0 }),
        options: SettingsSection.allCases.map { candidate in
          .init(candidate, candidate.title)
        }, fills: true, segmentHeight: Tokens.V1.Size.controlLg - Tokens.V1.Space.s2xs
      )
      .frame(width: min(Tokens.V1.Size.settingsForm, max(0, geometry.size.width - 32)))
      .runtimeAccessibilityIdentifier("settings.tabs")
      .runtimeAccessibilityIdentifier("settings.tabs.selected.\(section.rawValue)")
      .frame(maxWidth: .infinity)
    }
    .frame(height: Tokens.V1.Size.controlLg)
    .padding(.vertical, Tokens.V1.Space.md)
  }

  private var pageBar: some View {
    WorkspaceTopBar("设置") { EmptyView() }
  }

  enum Pane: String, CaseIterable, Identifiable {
    case models = "默认模型"
    case providers = "服务商"
    case live = "实时转写"
    case files = "录音导入"
    case voice = "纪要朗读"
    var id: String { rawValue }
    var symbol: String {
      switch self {
      case .models: return "sparkles"
      case .providers: return "server.rack"
      case .live: return "waveform"
      case .files: return "doc.badge.arrow.up"
      case .voice: return "speaker.wave.2"
      }
    }
  }

  @State private var pane: Pane = .models
  @SpeechPreferences private var liveOptions: DoubaoLiveOptions

  private var providerPane: some View {
    GeometryReader { geometry in
      let narrow = geometry.size.width < 695
      VStack(spacing: 0) {
        if narrow {
          ScrollView(.horizontal, showsIndicators: false) {
            V1SegmentedPicker("模型设置", selection: $pane,
              options: Pane.allCases.map { .init($0, $0.rawValue) })
          }.fixedSize(horizontal: false, vertical: true).padding(.bottom, 12)
        }
        HStack(alignment: .top, spacing: 0) {
          if !narrow {
            VStack(alignment: .leading, spacing: 5) {
              ForEach(Pane.allCases) { item in
                if item == .models || item == .live {
                  Text(item == .models ? "语言模型" : "语音服务")
                    .font(.system(size: 12, weight: .medium)).foregroundStyle(Tokens.V1.Color.ink3)
                    .padding(.leading, 12).padding(.top, item == .live ? 17 : 4).padding(.bottom, 3)
                }
                Button {
                  pane = item
                  recoveryDestination = nil
                } label: {
                  HStack(spacing: 10) {
                    Image(systemName: item.symbol).frame(width: 20)
                    Text(item.rawValue)
                  }
                  .font(.system(size: 14, weight: pane == item ? .semibold : .regular))
                  .foregroundStyle(pane == item ? Tokens.V1.Color.accent : Tokens.V1.Color.ink2)
                  .padding(.horizontal, 12).frame(maxWidth: .infinity, minHeight: 37, alignment: .leading)
                  .background(pane == item ? Color(light: 0xffffff, dark: 0x293b60) : Color.clear,
                              in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                  .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(pane == item ? .isSelected : [])
              }
            }
            .frame(width: 152)
            .padding(9)
            .padding(.bottom, 6)
            .background(Tokens.V1.Color.rail.opacity(0.83),
                        in: RoundedRectangle(cornerRadius: 20, style: .continuous))
          }
          ScrollViewReader { proxy in
            ScrollView {
              VStack(alignment: .leading, spacing: 19) {
                recoveryContextNotice(for: nil)
                if !secretDigest.isAccessible { keyAccessRow }
                providerContents
              }
              .frame(maxWidth: 644, alignment: .leading)
              .padding(.leading, narrow ? 0 : 23)
              .padding(.trailing, 6).padding(.vertical, 4).padding(.bottom, 24)
            }
            .id(pane)
            .onChange(of: recoveryDestination, initial: true) { _, destination in
              if let lane = destination?.lane { proxy.scrollTo(lane, anchor: .top) }
            }
          }
        }
        .environment(\.settingsCardLayout, true)
        .frame(maxWidth: 828, maxHeight: .infinity, alignment: .topLeading)
      }
      .padding(.horizontal, narrow ? 16 : 24)
      .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }
    .tint(Tokens.V1.Color.accent)
    .task(id: KeyRefresh(configuration: settingsStore.configuration, revision: settingsStore.secretRevision,
                         voiceRevision: voiceRevision)) {
      await reloadKeys(authorize: false)
    }
  }

  @ViewBuilder private var providerContents: some View {
    switch pane {
    case .models:
      SettingsFormGroup("默认模型", hint: "按用途选择服务商和模型，选择后自动保存。") {
        ForEach(activeLanes) { lane in
          VStack(alignment: .leading, spacing: 0) {
            if lane != .fastSummary { Divider().padding(.horizontal, 16) }
            recoveryContextNotice(for: lane)
            MeetingModelChoice(lane: lane, lanes: activeLanes, store: settingsStore,
              secretDigest: secretDigest, edit: { channelEditorRequest = ChannelEditorRequest(channel: $0) })
          }.id(lane)
        }
        if meetingQAEnabled { MeetingQAWebSearchSettingsRow() }
      } accessory: {
        Button { pane = .providers } label: { Label("管理服务商", systemImage: "server.rack") }
          .buttonStyle(.v1Outline)
      }
      SettingsFormGroup("语音服务") {
        serviceShortcut(.live, value: settingsStore.binding(for: .liveTranscriber).providerID == DoubaoRealtimeEngine.providerID
          ? "豆包流式 2.0 · \(liveOptions.delay.rawValue)" : "本机转写")
        Divider().padding(.horizontal, 16)
        serviceShortcut(.files, value: "豆包" + fileMethod.label)
        Divider().padding(.horizontal, 16)
        serviceShortcut(.voice, value: "豆包 TTS 3.0")
      }
    case .providers:
      ChannelManagementCard(
        registry: registry, settingsStore: settingsStore, secretDigest: secretDigest,
        onEdit: { channelEditorRequest = ChannelEditorRequest(channel: $0) },
        onCreate: { channelEditorRequest = ChannelEditorRequest(channel: nil) })
    case .live:
      DoubaoGuide(service: .realtime)
      ChannelRoleCard(role: .liveTranscriber, registry: registry, settingsStore: settingsStore,
        secretDigest: secretDigest, modelAssetManager: modelAssetManager, isRecording: isRecording) {
        if settingsStore.binding(for: .liveTranscriber).providerID != DoubaoRealtimeEngine.providerID {
          LocalModelsSettingsRow(manager: modelAssetManager, isRecording: isRecording) {
            if $0 == LocalModelKnownIDs.qwenLivePro { settingsStore.setLiveProMode(false) }
          }
        }
      }
      DoubaoLiveSettings()
    case .files:
      DoubaoGuide(service: fileMethod == .file ? .file : .realtime)
      FileRecognitionSettings(store: settingsStore, digest: secretDigest, method: $fileMethod)
      if fileMethod == .file {
        DoubaoFileSettings()
      } else {
        SettingsFormGroup("流式导入", hint: "按录音原速发送。档位、断句和文本处理沿用实时转写设置，导入音轨固定为 16 kHz。") {
          SettingsFormRow("当前参数", labelDetail: "\(liveOptions.delay.rawValue) · 静音 \(liveOptions.silenceMS) ms", isFirst: true) {
            Button("前往实时转写设置") { pane = .live }.buttonStyle(.v1Outline)
          }
        }
      }
    case .voice:
      DoubaoGuide(service: .speech)
      DoubaoReadAloudSettings(isAccessible: secretDigest.isAccessible, suffix: summary?.voice,
                              onSave: { voiceRevision += 1 })
    }
  }

  @AppStorage(ExternalRecordingImport.Method.preference) private var fileMethod: ExternalRecordingImport.Method = .file

  private var activeLanes: [LLMLane] {
    [.fastSummary, .slowSummary, .minutes] + (meetingQAEnabled ? [.meetingQA] : [])
  }

  private func serviceShortcut(_ item: Pane, value: String) -> some View {
    Button { pane = item } label: {
      HStack(spacing: 11) {
        Image(systemName: item.symbol).foregroundStyle(Tokens.V1.Color.accent).frame(width: 21)
        Text(item.rawValue).font(.system(size: 14, weight: .medium))
        Spacer()
        Text(value).foregroundStyle(Tokens.V1.Color.ink3)
        Image(systemName: "chevron.right").font(.caption).foregroundStyle(Tokens.V1.Color.ink4)
      }
      .padding(.horizontal, 17).frame(height: 46).contentShape(Rectangle())
    }.buttonStyle(.plain)
  }

  @ViewBuilder
  private func recoveryContextNotice(for lane: LLMLane?) -> some View {
    if let destination = recoveryDestination, destination.lane == lane {
      Text(
        destination.changed
          ? "本次失败使用的是原渠道；配置已改变或渠道已删除，请核对对应角色的当前选择。"
          : "正在查看本次失败使用的配置；修改和测试需手动操作。"
      )
      .font(Tokens.V1.Text.meta.font).foregroundStyle(Tokens.V1.Color.warn)
      .runtimeAccessibilityIdentifier("recovery.settings.context")
    }
  }

  private func consumeRecoveryRequest() {
    guard let request = recoveryRequest?.wrappedValue else { return }
    section = .providers
    switch request.target {
    case .pane(let target):
      recoveryDestination = nil
      pane = target
    case .failure(let context, let action):
      pane = .models
      let destination = RecoverySettingsDestination.resolve(
        context: context, action: action, configuration: settingsStore.configuration)
      recoveryDestination = destination
      if let id = destination.channelID, let channel = settingsStore.configuration.channel(id: id) {
        channelEditorRequest = ChannelEditorRequest(channel: channel, recoveryAction: action)
      }
    }
    recoveryRequest?.wrappedValue = nil
  }
}

/// 与模型选择无关的应用级设置单独摆页，避免麦克风采集夹在模型角色之间。

// 通用页/共享小件/渠道管理/编辑器/角色卡/存储卡 见各自文件(批4 拆分)。

struct ChannelEditorRequest: Identifiable {
  let channel: ProviderChannel?
  var recoveryAction: LLMRecoveryAdvice.Action? = nil

  var id: String { channel?.id ?? "new-channel" }
}

private struct MeetingModelChoice: View {
  let lane: LLMLane
  let lanes: [LLMLane]
  @ObservedObject var store: ProviderSettingsStore
  let secretDigest: any StoredSecretDigest
  let edit: (ProviderChannel?) -> Void
  @State private var choosing = false
  @State private var filter = ""
  @State private var error: String?
  @State private var testing = ConnectionTestState.idle
  @State private var confirmAll = false

  private var choice: RoleChannelSelection? { store.selection(for: lane) }
  private var channel: ProviderChannel? { choice.flatMap { store.configuration.channel(id: $0.channelID) } }
  private var title: String {
    switch lane {
    case .fastSummary: "即时摘要"
    case .slowSummary: "话题整理"
    case .minutes: "会后纪要"
    case .meetingQA: "会议助手"
    }
  }
  private var hint: String {
    switch lane {
    case .fastSummary: "约每 40 秒更新"
    case .slowSummary: "约每 150 秒更新"
    case .minutes: "提炼决策和待办"
    case .meetingQA: "提问、点名建议和主动检查"
    }
  }
  private var symbol: String {
    switch lane {
    case .fastSummary: "bolt"
    case .slowSummary: "text.alignleft"
    case .minutes: "doc.text"
    case .meetingQA: "bubble.left"
    }
  }

  var body: some View {
    VStack(alignment: .leading, spacing: 8) {
      HStack(spacing: 11) {
        Image(systemName: symbol)
          .font(.system(size: 15, weight: .medium))
          .foregroundStyle(lane == .minutes || lane == .meetingQA ? Tokens.V1.Color.iris : Tokens.V1.Color.accent)
          .frame(width: 35, height: 35)
          .background(lane == .minutes || lane == .meetingQA ? Tokens.V1.Color.mist : Tokens.V1.Color.accentSoft,
                      in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        VStack(alignment: .leading, spacing: 4) {
          Text(title).font(.system(size: 14, weight: .semibold))
          Text(hint).font(.caption).foregroundStyle(Tokens.V1.Color.ink3)
        }
        .fixedSize(horizontal: true, vertical: false)
        Spacer(minLength: 0)
        Button { filter = ""; choosing = true } label: {
          HStack {
            VStack(alignment: .leading, spacing: 3) {
              Text(choice.flatMap { $0.model.isEmpty ? nil : $0.model } ?? "选择模型")
                .font(.system(size: 13, weight: .medium)).lineLimit(1).truncationMode(.middle)
              if let channel {
                Text(channel.name).font(.caption).foregroundStyle(Tokens.V1.Color.ink3).lineLimit(1)
              }
            }
            Spacer(minLength: 4)
            Image(systemName: "chevron.up.chevron.down").font(.caption)
          }
          .padding(.horizontal, 11).frame(maxWidth: 250, minHeight: 47)
          .background(Tokens.V1.Color.paper2.opacity(0.8), in: RoundedRectangle(cornerRadius: 13, style: .continuous))
          .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(title) · \(channel?.name ?? "") · \(choice?.model ?? "选择模型")")
        .popover(isPresented: $choosing) { choices }
        Menu {
          Button("测试连接") { test() }.disabled(testing.isRunning || channel == nil || (!secretDigest.isAccessible && !store.usesChatGPTPlan(for: lane)))
          Button("编辑服务商") { edit(channel) }.disabled(channel == nil)
          if let channel, let choice, !choice.model.isEmpty,
            lanes.allSatisfy({ channel.supportedRoles.contains($0.role) }) {
            Button("应用到所有用途…") { confirmAll = true }
          }
          let levels = store.supportedReasoningLevels(for: lane)
          if levels.count > 1 {
            Divider()
            Menu("推理强度 · \(store.effectiveReasoningEffort(for: lane).displayName)") {
              ForEach(levels.sorted(), id: \.rawValue) { level in
                Button {
                  store.updateReasoningEffort(level, for: lane)
                } label: {
                  if level == store.effectiveReasoningEffort(for: lane) {
                    Label(level.displayName, systemImage: "checkmark")
                  } else { Text(level.displayName) }
                }
              }
            }
          }
        } label: { Image(systemName: "ellipsis").frame(width: 22, height: 26) }
        .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize()
        .accessibilityLabel("\(title)选项")
      }
      if let error = error ?? store.selectionIssue(for: lane) {
        Text(error).font(.caption).foregroundStyle(Tokens.V1.Color.warn)
      } else if secretDigest.isAccessible, let channel, channel.providerID != ChatGPTPlanContract.providerID,
                !secretDigest.exists(slot: .apiKey, forChannel: channel) {
        Button("配置 \(channel.name) 的 API Key") { edit(channel) }.buttonStyle(.link)
      }
      if let note = store.reasoningFallbackNotice(for: lane) {
        Text(note).font(.caption).foregroundStyle(Tokens.V1.Color.warn)
      }
      if store.usesChatGPTPlan(for: lane) { ChatGPTUsageRow() }
      if case .recovery(let advice) = testing { LLMRecoveryNotice(advice: advice) }
      else if let note = testing.settingsNote {
        Text(note).font(.caption).foregroundStyle(testing.isFailure ? Tokens.V1.Color.warn : Tokens.V1.Color.accent)
      }
    }
    .padding(.horizontal, 16).padding(.vertical, 13)
    .onChange(of: choice) { _, _ in testing = .idle }
    .onChange(of: store.secretRevision) { _, _ in testing = .idle; error = nil }
    .confirmationDialog("将 \(choice?.model ?? "") 用于所有语言模型任务？",
                        isPresented: $confirmAll, titleVisibility: .visible) {
      Button("应用到所有用途") {
        if let channel, let choice { assign(channel, choice.model, to: lanes) }
      }
      Button("取消", role: .cancel) {}
    } message: { Text("将替换各项任务当前的服务商和模型。语音设置保持不变。") }
  }

  private func models(_ candidate: ProviderChannel) -> [String] {
    var options = candidate.availableModels
    if options.isEmpty, let current = store.selection(for: lane), candidate.id == current.channelID,
       !current.model.isEmpty { options = [current.model] }
    return options.filter { filter.isEmpty || $0.localizedCaseInsensitiveContains(filter)
      || candidate.name.localizedCaseInsensitiveContains(filter) }
  }

  private var choices: some View {
    let available = store.channelsSupporting(role: lane.role).filter {
      ($0.id == channel?.id || $0.providerID == ChatGPTPlanContract.providerID ||
       (!secretDigest.isAccessible && !store.channelReferences(id: $0.id).isEmpty) ||
       secretDigest.exists(slot: .apiKey, forChannel: $0)) && !models($0).isEmpty
    }
    return VStack(alignment: .leading, spacing: 10) {
      TextField("搜索服务商或模型", text: $filter).textFieldStyle(.roundedBorder)
      if available.isEmpty {
        Text("没有可选模型，可添加服务商或手动添加模型。").foregroundStyle(.secondary).padding(.vertical, 8)
      } else {
        ScrollView {
          LazyVStack(alignment: .leading, spacing: 5) {
            ForEach(available) { candidate in
              Text(candidate.name).font(.caption.weight(.medium)).foregroundStyle(.secondary)
              ForEach(models(candidate), id: \.self) { model in
                let current = candidate.id == channel?.id && choice?.model == model
                Button {
                  assign(candidate, model, to: [lane])
                  choosing = false
                } label: {
                  HStack {
                    Text(model).lineLimit(1).truncationMode(.middle)
                    Spacer()
                    if current { Image(systemName: "checkmark").foregroundStyle(Tokens.V1.Color.accent) }
                  }.padding(8).contentShape(Rectangle())
                    .background(current ? Tokens.V1.Color.accentSoft : Color.clear, in: RoundedRectangle(cornerRadius: 6))
                }.buttonStyle(.plain).help(model)
              }
            }
          }
        }
        .frame(height: min(234, CGFloat(available.reduce(0) { $0 + models($1).count + 1 }) * 36))
      }
      Divider()
      HStack {
        Button("添加服务商…") { choosing = false; edit(nil) }
        Spacer()
        if let channel {
          Button("管理模型…") { choosing = false; edit(channel) }
        }
      }.buttonStyle(.link)
    }
    .padding(14).frame(width: 318)
  }

  private func assign(_ channel: ProviderChannel, _ model: String, to lanes: [LLMLane]) {
    do {
      try store.assignModel(model, channelID: channel.id, to: lanes)
      error = nil
    } catch { self.error = error.localizedDescription }
  }

  private func test() {
    let current = choice
    testing = .running
    Task { @MainActor in
      let result = await ConnectionTestRunner.run(context: store.failureContext(feature: .connectionTest, lane: lane)) {
        try store.makeConnectionTestLLMClient(for: lane)
      }
      if choice == current && testing.isRunning { testing = result }
    }
  }
}

private struct FileRecognitionSettings: View {
  @ObservedObject var store: ProviderSettingsStore
  let digest: any StoredSecretDigest
  @Binding var method: ExternalRecordingImport.Method
  @State private var draft = ""
  @State private var testing = false
  @State private var result: String?
  @State private var valid = false

  var body: some View {
    let binding = ExternalRecordingImport.speechBinding
    SettingsFormGroup("录音导入", hint: "仅用于手动选择的音频或视频。结束会议时不会再次上传录音。") {
      RecordingMethodTabs(method: $method)
        .padding(.horizontal, 15).padding(.vertical, 13)
      SettingsFormNote(method == .file
        ? "直接提交音轨，在后台识别。单个文件时长须小于 5 小时。"
        : "使用流式语音识别服务，适合没有开通录音文件识别的情况。")
      if digest.isAccessible {
        Divider()
        SecretRow(label: "豆包语音 API Key", isSaved: digest.exists(slot: .apiKey, for: binding),
          suffix: digest.suffix(slot: .apiKey, for: binding), draft: $draft,
          onSave: { try store.saveSecret(draft, slot: .apiKey, for: binding) })
        .frame(maxWidth: .infinity, alignment: .leading).padding(16)
      }
      SettingsFormNote("与实时转写共用语音密钥，修改后两处同时生效。")
      if method == .file && digest.isAccessible {
        SettingsFormRow("服务权限") {
          Button(testing ? "检查中…" : "检查文件识别权限") {
            result = nil
            testing = true
            Task { @MainActor in
              defer { testing = false }
              do {
                let key = try store.loadSecret(slot: .apiKey, for: binding) ?? ""
                try await ExternalRecordingImport.checkFileAccess(apiKey: key)
                valid = true
                result = "录音文件识别 2.0 已连接"
              } catch {
                valid = false
                result = "无法验证权限，请检查网络、API Key 和模型开通状态。"
              }
            }
          }.buttonStyle(.v1Outline).disabled(testing || !draft.isEmpty)
        }
        if let result { SettingsFormNote(result, tone: valid ? .meta : .warn) }
      }
    }
    .onChange(of: store.secretRevision) { _, _ in result = nil }
    .onChange(of: method) { _, _ in result = nil }
  }
}
