import AppKit
import FishMeetingCore
import SwiftUI

/// Keep the public preset resolution helpers for existing clients. The editor
/// now retains a separate in-memory draft for each provider.
public enum ChannelPresetSwitchPolicy {
  public static func resolvedBaseURL(
    current: String,
    previousDefault: String,
    newDefault: String
  ) -> String {
    current.isEmpty || current == previousDefault ? newDefault : current
  }

  public static func resolvedModels(
    current: [String],
    previousDefault: [String],
    newDefault: [String]
  ) -> [String] {
    current.isEmpty || current == previousDefault ? newDefault : current
  }
}

/// Only the active draft can be saved. No key or endpoint follows a provider change.
struct ProviderEditorDraft {
  var channel: ProviderChannel
  var key = ""
  var catalog: [String]?
  var query = ""
  var onlySelected = false
  var selectedTestModel = ""

  init(channel: ProviderChannel) { self.channel = channel }

  init(preset: ProviderDescriptor) {
    channel = ProviderChannel(
      id: "draft", name: preset.id == "custom-openai-compatible" ? "自定义服务" : preset.displayName,
      providerID: preset.id, baseURL: preset.defaultBaseURL, secretReference: "channel.draft",
      supportedRoles: preset.supportedRoles)
  }

  var selected: [String] { channel.availableModels }
  var input: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }
  var found: [String] {
    var seen = Set<String>()
    let source = onlySelected ? selected : (catalog ?? []) + selected
    let term = input
    return source.filter { seen.insert($0).inserted && (term.isEmpty || $0.localizedCaseInsensitiveContains(term)) }
  }
  var canAdd: Bool {
    !input.isEmpty && input.utf8.count <= 512 && !selected.contains(input)
      && input.rangeOfCharacter(from: .controlCharacters) == nil
  }

  mutating func toggle(_ id: String) {
    if selected.contains(id) {
      channel.availableModels.removeAll { $0 == id }
    } else {
      channel.availableModels.append(id)
      selectedTestModel = id
    }
  }

  /// Return selects an unambiguous search result. Creating an arbitrary ID
  /// while results are visible requires the explicit “添加 ID” action.
  mutating func submitSearch() {
    guard !input.isEmpty else { return }
    let candidates = found
    let exact = candidates.first { $0 == input }
    if let match = exact ?? (candidates.count == 1 ? candidates.first : nil) {
      if !selected.contains(match) { toggle(match) }
      selectedTestModel = match
      query = ""
    } else if candidates.isEmpty && !onlySelected {
      addInput()
    }
  }

  mutating func addInput() {
    guard canAdd else { return }
    let id = input
    channel.availableModels.append(id)
    selectedTestModel = id
    query = ""
    onlySelected = true
  }
}

public struct ChannelEditorView: View {
  private enum Tab: String, CaseIterable {
    case connection = "连接设置"
    case models = "模型列表"
    case roles = "使用范围"

    var symbol: String {
      switch self {
      case .connection: "key.horizontal"
      case .models: "square.stack.3d.up"
      case .roles: "slider.horizontal.3"
      }
    }
  }

  private let existingChannel: ProviderChannel?
  private let registry: ProviderRegistry
  @ObservedObject private var settingsStore: ProviderSettingsStore
  private let secretDigest: any StoredSecretDigest
  private var requestAccess: (() -> Void)?
  private var requestingAccess = false
  private var keyFailure: String?
  private var initialRecoveryAction: LLMRecoveryAdvice.Action?
  @Environment(\.dismiss) private var dismiss
  @State private var tab = Tab.connection
  @State private var draft: ProviderEditorDraft
  @State private var inactive: [String: ProviderEditorDraft] = [:]
  @State private var createdChannel: ProviderChannel?
  @State private var connectionState = ConnectionTestState.idle
  @State private var fetchTask: Task<Void, Never>?
  @State private var probeTask: Task<Void, Never>?
  @State private var modelsHint: String?
  @State private var saveError: String?
  @FocusState private var focus: Field?
  private enum Field { case key, address, model }

  public init(
    channel: ProviderChannel?, registry: ProviderRegistry, settingsStore: ProviderSettingsStore,
    secretDigest: any StoredSecretDigest
  ) {
    existingChannel = channel
    self.registry = registry
    self.settingsStore = settingsStore
    self.secretDigest = secretDigest
    let preset = registry.provider(id: "deepseek", for: .minutesLLM) ?? registry.providers[0]
    _draft = State(initialValue: channel.map(ProviderEditorDraft.init(channel:)) ?? ProviderEditorDraft(preset: preset))
  }

  init(
    request: ChannelEditorRequest, registry: ProviderRegistry, settingsStore: ProviderSettingsStore,
    secretDigest: any StoredSecretDigest, requestingAccess: Bool, keyFailure: String?,
    requestAccess: @escaping () -> Void
  ) {
    self.init(channel: request.channel, registry: registry, settingsStore: settingsStore, secretDigest: secretDigest)
    self.initialRecoveryAction = request.recoveryAction
    self.requestAccess = requestAccess
    self.requestingAccess = requestingAccess
    self.keyFailure = keyFailure
  }

  private var persistedChannel: ProviderChannel? {
    guard let saved = createdChannel ?? existingChannel else { return nil }
    return settingsStore.configuration.channel(id: saved.id) ?? saved
  }
  private var providerID: String { draft.channel.providerID }
  private var descriptor: ProviderDescriptor? { registry.providers.first { $0.id == providerID } }
  private var isChatGPTAccount: Bool { providerID == ChatGPTPlanContract.providerID }
  private var probeChannel: ProviderChannel {
    if isChatGPTAccount, let persistedChannel { return persistedChannel }
    return draft.channel
  }
  private var models: [String] { isChatGPTAccount ? probeChannel.availableModels : draft.selected }
  private var testModel: String {
    models.contains(draft.selectedTestModel) ? draft.selectedTestModel : models.first ?? ""
  }
  private var keyInput: String? {
    let value = draft.key.trimmingCharacters(in: .whitespacesAndNewlines)
    return value.isEmpty ? nil : value
  }
  private var hostChanged: Bool {
    guard let channel = persistedChannel, !isChatGPTAccount else { return false }
    return !channel.canReuseKey(for: draft.channel.baseURL, provider: providerID)
  }
  private var storedKey: Bool {
    guard secretDigest.isAccessible, let channel = persistedChannel, !hostChanged else { return false }
    return secretDigest.exists(slot: .apiKey, forChannel: channel)
  }
  private var needsKeyAccess: Bool {
    persistedChannel != nil && !secretDigest.isAccessible && !hostChanged
  }
  private var credentialPlaceholder: String {
    if needsKeyAccess { return "本机密钥暂不可用" }
    return storedKey ? "留空保留当前密钥" : "粘贴 API Key"
  }

  private var hasAddress: Bool {
    let address = draft.channel.baseURL.trimmingCharacters(in: .whitespacesAndNewlines)
    guard let url = URL(string: address), let scheme = url.scheme?.lowercased(),
          ["http", "https"].contains(scheme), url.user == nil, url.password == nil,
          url.fragment == nil, let host = url.host, !host.isEmpty else { return false }
    return scheme == "https" || (providerID != AnthropicMessagesContract.providerID &&
      ["localhost", "127.0.0.1", "[::1]"].contains(host.lowercased()))
  }
  private var canProbe: Bool {
    if isChatGPTAccount { return persistedChannel != nil && secretDigest.isAccessible }
    return hasAddress && (keyInput != nil || storedKey)
  }
  private var canSave: Bool {
    guard secretDigest.isAccessible, !draft.channel.name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
          fetchTask == nil, !draft.channel.supportedRoles.isEmpty else { return false }
    return isChatGPTAccount || (canProbe && !models.isEmpty)
  }

  public var body: some View {
    HStack(spacing: 0) {
      if existingChannel == nil {
        ProviderTabRail(providers: ConnectionManagedProviderPresentation.descriptors(in: registry),
                        current: providerID, select: selectProvider)
          .disabled(createdChannel != nil)
        Divider()
      }
      VStack(spacing: 0) {
        editorHeader
        Group {
          switch tab {
          case .connection: ScrollView { connectionPanel }
          case .models: modelPanel
          case .roles: ScrollView { capabilitySection.padding(26) }
          }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .id(providerID)
        footer
      }
      .frame(width: 570)
    }
    .frame(height: min(636, max(480, (NSScreen.main?.visibleFrame.height ?? 820) - 112)))
    .foregroundStyle(Tokens.V1.Color.ink)
    .background(Tokens.V1.Color.raised)
    .runtimeAccessibilityIdentifier("settings.channel.editor")
    .onAppear { if let initialRecoveryAction { recover(initialRecoveryAction) } }
    .onChange(of: testModel) { _, _ in resetProbe() }
    .onChange(of: draft.channel) { _, _ in saveError = nil }
    .onDisappear {
      invalidateRequests()
      inactive.removeAll()
      draft.key = ""
    }
    .environment(\.llmRecoveryServices, LLMRecoveryServices(settings: settingsStore) { request in
      if case .failure(_, let action) = request.target { recover(action) }
    })
  }

  private var editorHeader: some View {
    VStack(spacing: 16) {
      HStack(spacing: 14) {
        ProviderLogo(id: providerID, size: 64)
          .shadow(color: .black.opacity(0.05), radius: 5, y: 2)
        VStack(alignment: .leading, spacing: 4) {
          Text(descriptor?.displayName ?? draft.channel.name).font(.system(size: 21, weight: .semibold))
            .lineLimit(1).minimumScaleFactor(0.8)
          Text(isChatGPTAccount ? "使用 ChatGPT 计划用量" :
              (URL(string: draft.channel.baseURL)?.host ?? "OpenAI 兼容接口"))
            .font(.system(size: 12)).foregroundStyle(Tokens.V1.Color.ink3).lineLimit(1)
        }
        Spacer()
        if !isChatGPTAccount {
          Button(action: fetchModels) {
            Label(fetchTask == nil ? (draft.catalog == nil ? "获取模型列表" : "刷新模型列表") : "正在获取…",
                  systemImage: fetchTask == nil ? "arrow.triangle.2.circlepath" : "clock")
          }
          .buttonStyle(.v1Outline)
          .disabled(fetchTask != nil || !canProbe)
          .help(canProbe ? "只请求模型目录，不发送对话" :
                  (needsKeyAccess ? "请先检查本机密钥文件" : "请先填写服务地址和 API Key"))
          .runtimeAccessibilityIdentifier("settings.channel.editor.fetch-models")
        }
      }
      HStack(spacing: 6) {
        ForEach(Tab.allCases, id: \.self) { item in
          let active = tab == item
          Button { tab = item } label: {
            HStack(spacing: 6) {
              Image(systemName: item.symbol)
              Text(item.rawValue)
              if item == .models && !models.isEmpty {
                Text("\(models.count)").font(.system(size: 11, weight: .semibold)).monospacedDigit()
                  .padding(.horizontal, 6).padding(.vertical, 1)
                  .background(Tokens.V1.Color.paper3, in: Capsule())
              }
            }
            .font(.system(size: 13, weight: active ? .semibold : .medium))
            .foregroundStyle(active ? Tokens.V1.Color.accent : Tokens.V1.Color.ink3)
            .frame(maxWidth: .infinity).frame(height: 33).contentShape(Rectangle())
            .background {
              if active {
                RoundedRectangle(cornerRadius: 8).fill(Tokens.V1.Color.raised)
                  .shadow(color: .black.opacity(0.09), radius: 2, y: 1)
              }
            }
          }
          .buttonStyle(.plain).accessibilityAddTraits(active ? .isSelected : [])
        }
      }
      .padding(4).background(Tokens.V1.Color.paper2, in: RoundedRectangle(cornerRadius: 12))
    }
    .padding(.horizontal, 24).padding(.top, 22).padding(.bottom, 15)
    .background(LinearGradient(colors: [Tokens.V1.Color.accentSoft.opacity(0.48),
                                       Tokens.V1.Color.raised], startPoint: .topLeading, endPoint: .bottom))
  }

  private var connectionPanel: some View {
    VStack(alignment: .leading, spacing: 16) {
      field("显示名称") {
        TextField("给这个连接取个名字", text: $draft.channel.name)
          .runtimeAccessibilityIdentifier("settings.channel.editor.name")
      }
      if isChatGPTAccount {
        if let channel = persistedChannel, let service = settingsStore.chatGPTPlan, secretDigest.isAccessible {
          ChatGPTAccountSection(channel: channel, settingsStore: settingsStore, service: service)
        } else {
          Text(persistedChannel == nil ? "添加并继续后，登录 ChatGPT 账户即可获取模型列表。" : "读取本机凭证后可管理账户。")
            .foregroundStyle(Tokens.V1.Color.ink3)
        }
      } else {
        field("服务地址 · Base URL") {
          TextField("https://api.example.com/v1", text: connectionBinding(\.channel.baseURL))
            .focused($focus, equals: .address)
            .runtimeAccessibilityIdentifier("settings.channel.editor.base-url")
        } accessory: {
          if let preset = descriptor?.defaultBaseURL, !preset.isEmpty, preset != draft.channel.baseURL {
            Button("恢复默认") { connectionBinding(\.channel.baseURL).wrappedValue = preset }
              .buttonStyle(.textAction)
          }
        }
        if !draft.channel.baseURL.isEmpty && !hasAddress {
          notice("请输入有效的 HTTPS 服务地址，仅本机兼容网关可使用 HTTP。")
        } else if hostChanged {
          notice("服务地址已变更，请为新地址填写密钥。")
        } else if providerID == "custom-openai-compatible" {
          Text("请包含版本路径，例如 /v1。也可填写完整的 /chat/completions 地址。")
            .font(.caption).foregroundStyle(Tokens.V1.Color.ink3)
        }
        field("API Key") {
          SecureField(credentialPlaceholder, text: connectionBinding(\.key))
            .focused($focus, equals: .key)
            .runtimeAccessibilityIdentifier("settings.channel.editor.apikey")
            .onSubmit { if canProbe { fetchModels() } }
            .disabled(needsKeyAccess)
        } accessory: {
          if needsKeyAccess {
            Label("本机密钥暂不可用", systemImage: "lock.fill")
              .font(.caption).foregroundStyle(Tokens.V1.Color.ink3)
          } else if storedKey, let channel = persistedChannel,
             let suffix = secretDigest.suffix(slot: .apiKey, forChannel: channel) {
            Label(keyInput == nil ? "已保存 ····\(suffix)" : "保存后替换 ····\(suffix)", systemImage: "lock.fill")
              .font(.caption).foregroundStyle(Tokens.V1.Color.accent)
          }
        }
      }
      if !models.isEmpty {
        VStack(alignment: .leading, spacing: 8) {
          HStack {
            Text("测试模型").font(.system(size: 13, weight: .medium))
            ChoiceList(label: "测试模型",
              selection: Binding(get: { testModel }, set: { draft.selectedTestModel = $0 }),
              options: models.map { ($0, $0) })
              .frame(maxWidth: 280)
            Spacer()
            Button("管理模型") { tab = .models }.buttonStyle(.textAction)
          }
          HStack(alignment: .firstTextBaseline, spacing: 10) {
            ConnectionTestRow(state: connectionState, action: canProbe ? { runConnectionTest() } : nil)
              .runtimeAccessibilityIdentifier("settings.channel.editor.test")
            if connectionState == .idle {
              Text("会发送一条简短提问，可能产生少量用量。")
                .font(.system(size: 12)).foregroundStyle(Tokens.V1.Color.ink3)
            }
          }
        }
      } else if !isChatGPTAccount {
        HStack(spacing: 12) {
          Image(systemName: "square.stack.3d.up").font(.system(size: 19)).foregroundStyle(Tokens.V1.Color.accent)
          VStack(alignment: .leading, spacing: 3) {
            Text("选择要使用的模型").font(.system(size: 13, weight: .semibold))
            Text("填好密钥后获取列表，也可以直接输入模型 ID。")
              .font(.system(size: 12)).foregroundStyle(Tokens.V1.Color.ink3)
          }
          Spacer(minLength: 4)
          Button("手动添加") { recover(.editModel) }.buttonStyle(.v1Outline)
        }
        .padding(15).background(Tokens.V1.Color.paper, in: RoundedRectangle(cornerRadius: 12))
      }
    }
    .padding(.horizontal, 25).padding(.top, 5).padding(.bottom, 18)
    .frame(maxWidth: .infinity, alignment: .leading)
  }

  private func field<Content: View, Accessory: View>(
    _ title: String, @ViewBuilder content: () -> Content,
    @ViewBuilder accessory: () -> Accessory = { EmptyView() }
  ) -> some View {
    VStack(alignment: .leading, spacing: 7) {
      HStack {
        Text(title).font(.system(size: 13, weight: .medium))
        Spacer()
        accessory()
      }
      content().textFieldStyle(.plain).font(.system(size: 14))
        .padding(.horizontal, 12).frame(height: 38)
        .background(Tokens.V1.Color.paper, in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Tokens.V1.Color.rule))
        .accessibilityLabel(title)
    }
  }

  private func notice(_ text: String) -> some View {
    Text(text).font(.system(size: 12)).foregroundStyle(Tokens.V1.Color.warn)
      .fixedSize(horizontal: false, vertical: true)
  }

  private var footer: some View {
    VStack(alignment: .leading, spacing: 12) {
      Divider()
      if let message = saveError ?? keyFailure { notice(message).padding(.horizontal, 24) }
      HStack(spacing: 10) {
        if !secretDigest.isAccessible, let requestAccess {
          Label("无法读取本机凭证", systemImage: "lock").font(.system(size: 12))
            .foregroundStyle(Tokens.V1.Color.ink3)
          Button(requestingAccess ? "正在读取…" : "重试读取", action: requestAccess)
            .buttonStyle(.v1Outline).disabled(requestingAccess)
        } else if tab == .models && !isChatGPTAccount {
          Text(models.isEmpty ? "请至少选择一个模型" : "已选 \(models.count) 个模型")
            .font(.system(size: 12)).foregroundStyle(Tokens.V1.Color.ink3)
          Button(canProbe ? "返回连接设置" : "填写连接信息") { tab = .connection }.buttonStyle(.textAction)
        } else {
          Label(isChatGPTAccount ? "ChatGPT 登录凭证以明文保存在此 Mac 上" : "密钥以明文保存在此 Mac 上", systemImage: "lock")
            .font(.system(size: 12)).foregroundStyle(Tokens.V1.Color.ink3)
        }
        Spacer(minLength: 6)
        Button(createdChannel == nil ? "取消" : "关闭") { dismiss() }
          .buttonStyle(.toolbarPill).keyboardShortcut(.cancelAction)
        Button(isChatGPTAccount && persistedChannel == nil ? "添加并继续" : "保存") { saveChannel() }
          .buttonStyle(.toolbarPillAccent).disabled(!canSave)
          .runtimeAccessibilityIdentifier("settings.channel.editor.save")
      }
      .padding(.horizontal, 24).padding(.bottom, 16)
    }
  }

  private var modelPanel: some View {
    let rows = isChatGPTAccount ? models.filter { draft.input.isEmpty || $0.localizedCaseInsensitiveContains(draft.input) } : draft.found
    let selected = Set(models)
    let fetched = Set(draft.catalog ?? [])
    return VStack(alignment: .leading, spacing: 11) {
      HStack(spacing: 9) {
        Image(systemName: "magnifyingglass").foregroundStyle(Tokens.V1.Color.ink3)
        TextField(isChatGPTAccount ? "搜索账户模型" : "搜索模型，或输入完整模型 ID", text: $draft.query)
          .textFieldStyle(.plain).focused($focus, equals: .model)
          .onSubmit { if !isChatGPTAccount { draft.submitSearch() } }
        if !draft.query.isEmpty {
          Button { draft.query = "" } label: { Image(systemName: "xmark.circle.fill") }
            .buttonStyle(.plain).foregroundStyle(Tokens.V1.Color.ink3).accessibilityLabel("清空搜索")
        }
        if !isChatGPTAccount {
          Button { draft.addInput() } label: { Label("添加 ID", systemImage: "plus") }
            .buttonStyle(.textAction).disabled(!draft.canAdd)
        }
      }
      .padding(.horizontal, 12).frame(height: 39)
      .background(Tokens.V1.Color.paper, in: RoundedRectangle(cornerRadius: 10))
      .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Tokens.V1.Color.rule))
      HStack(spacing: 8) {
        if isChatGPTAccount {
          Text("账户目录 · \(models.count) 个模型")
          Spacer()
          Button("管理账户") { tab = .connection }.buttonStyle(.textAction)
        } else {
          Text(draft.catalog.map { "服务商返回 \($0.count) 个候选模型" } ?? "获取目录或手动添加模型")
          Spacer()
          Toggle("只看已选（\(models.count)）", isOn: $draft.onlySelected).toggleStyle(.checkbox)
        }
      }.font(.system(size: 12)).foregroundStyle(Tokens.V1.Color.ink3)
      if let modelsHint { notice(modelsHint) }
      if fetchTask != nil {
        HStack {
          ProgressView().controlSize(.small)
          Text("正在获取模型列表…")
          Spacer()
          Button("停止获取") { cancelFetch() }.buttonStyle(.textAction)
        }
      }
      if rows.isEmpty {
        if fetchTask == nil {
          emptyModels.frame(maxWidth: .infinity, maxHeight: .infinity)
        } else { Spacer() }
      } else {
        ScrollView {
          LazyVStack(spacing: 4) {
            ForEach(rows, id: \.self) { id in
              let chosen = selected.contains(id)
              Button {
                if !isChatGPTAccount { draft.toggle(id) }
              } label: {
                HStack(spacing: 11) {
                  Image(systemName: isChatGPTAccount ? "cpu" : (chosen ? "checkmark.square.fill" : "square"))
                    .font(.system(size: 16)).foregroundStyle(chosen ? Tokens.V1.Color.accent : Tokens.V1.Color.ink4)
                  Text(id).font(.system(size: 13, weight: chosen ? .medium : .regular, design: .monospaced))
                    .lineLimit(2).truncationMode(.middle).multilineTextAlignment(.leading)
                  Spacer(minLength: 4)
                  if draft.catalog != nil && !fetched.contains(id) {
                    Text("目录外").font(.caption).foregroundStyle(Tokens.V1.Color.ink3)
                  }
                }
                .padding(.horizontal, 11).padding(.vertical, 9)
                .background(chosen ? Tokens.V1.Color.accentSoft.opacity(0.72) : Tokens.V1.Color.paper,
                            in: RoundedRectangle(cornerRadius: 9))
                .contentShape(Rectangle())
              }
              .buttonStyle(.plain).help(id)
              .contextMenu {
                Button("复制模型 ID") {
                  NSPasteboard.general.clearContents()
                  NSPasteboard.general.setString(id, forType: .string)
                }
                if chosen {
                  Button("设为测试模型") { draft.selectedTestModel = id; tab = .connection }
                }
              }
              .accessibilityAddTraits(chosen ? .isSelected : [])
            }
          }
        }
        if !isChatGPTAccount {
          HStack {
            Text("目录仅供参考，可在连接设置中测试所选模型。")
              .font(.system(size: 12)).foregroundStyle(Tokens.V1.Color.ink3)
            Spacer()
            Button("去测试") { tab = .connection }.buttonStyle(.textAction).disabled(models.isEmpty)
          }
        }
      }
    }
    .padding(.horizontal, 24).padding(.bottom, 15)
    .runtimeAccessibilityIdentifier("settings.channel.editor.models")
  }

  private var emptyModels: some View {
    VStack(spacing: 10) {
      Image(systemName: draft.input.isEmpty ? "square.stack.3d.up" : "magnifyingglass")
        .font(.system(size: 29, weight: .light)).foregroundStyle(Tokens.V1.Color.accent)
      if !draft.input.isEmpty {
        Text("没有匹配的模型").font(.headline)
        if !isChatGPTAccount && draft.canAdd {
          Button("添加「\(draft.input)」") { draft.addInput() }.lineLimit(1).buttonStyle(.textAction)
        }
      } else if isChatGPTAccount {
        Button("前往连接设置，登录或刷新模型目录") { tab = .connection }.buttonStyle(.textAction)
      } else if draft.onlySelected {
        Button("查看全部候选模型") { draft.onlySelected = false }.buttonStyle(.textAction)
      } else {
        Text("暂无模型").font(.headline)
        Text(providerID == "volcengine-ark" ? "可在上方输入模型 ID 或 ep- 开头的接入点 ID。" :
               "使用右上角的「获取模型列表」，或在上方输入模型 ID。")
          .font(.system(size: 12)).foregroundStyle(Tokens.V1.Color.ink3)
        if !canProbe {
          Button("填写连接信息") { tab = .connection }.buttonStyle(.textAction)
        }
      }
    }
  }

  private var capabilitySection: some View {
    VStack(alignment: .leading, spacing: 13) {
      Text("允许哪些功能使用此服务商").font(.system(size: 15, weight: .semibold))
      ForEach((descriptor?.supportedRoles ?? []).sorted(by: { $0.rawValue < $1.rawValue })) { role in
        Toggle(isOn: Binding(get: { draft.channel.supportedRoles.contains(role) }, set: { allowed in
          if allowed { draft.channel.supportedRoles.insert(role) }
          else { draft.channel.supportedRoles.remove(role) }
        })) {
          Label(role.displayName, systemImage: role == .minutesLLM ? "doc.text" : "sparkles")
            .font(.system(size: 14, weight: .medium))
        }
        .toggleStyle(.switch).tint(Tokens.V1.Color.accent)
        .padding(16).background(Tokens.V1.Color.paper, in: RoundedRectangle(cornerRadius: 12))
      }
      if draft.channel.supportedRoles.isEmpty { notice("请至少保留一个使用范围。") }
      Text("保存后，在「默认模型」中为各项功能选择具体模型。")
        .font(.system(size: 12)).foregroundStyle(Tokens.V1.Color.ink3)
      if let channel = persistedChannel {
        let references = settingsStore.channelReferences(id: channel.id)
        if !references.isEmpty {
          Text("正在使用此连接的功能有\(references.map(\.displayName).joined(separator: "、"))。移除前，请先在默认模型中切换服务商。")
            .font(.system(size: 12)).foregroundStyle(Tokens.V1.Color.ink3)
        }
      }
    }.frame(maxWidth: .infinity, alignment: .leading)
  }

  private func selectProvider(_ provider: ProviderDescriptor) {
    guard provider.id != providerID, persistedChannel == nil else { return }
    focus = nil
    invalidateRequests()
    inactive[providerID] = draft
    draft = inactive.removeValue(forKey: provider.id) ?? ProviderEditorDraft(preset: provider)
    tab = .connection
  }

  private func connectionBinding(_ path: WritableKeyPath<ProviderEditorDraft, String>) -> Binding<String> {
    Binding(get: { draft[keyPath: path] }, set: { value in
      guard value != draft[keyPath: path] else { return }
      invalidateRequests()
      draft.catalog = nil
      draft[keyPath: path] = value
    })
  }

  private func recover(_ action: LLMRecoveryAdvice.Action) {
    tab = action == .editModel ? .models : .connection
    focus = action == .editModel ? .model : (action == .editKey ? .key : .address)
  }

  private func resetProbe() {
    probeTask?.cancel()
    probeTask = nil
    connectionState = .idle
  }

  private func cancelFetch() {
    fetchTask?.cancel()
    fetchTask = nil
  }

  private func invalidateRequests() {
    cancelFetch()
    resetProbe()
    modelsHint = nil
    saveError = nil
  }

  private func saveChannel() {
    guard canSave else { return }
    saveError = nil
    do {
      var channel = draft.channel
      if let persisted = persistedChannel {
        if isChatGPTAccount {
          channel = persisted
          channel.name = draft.channel.name
          channel.supportedRoles = draft.channel.supportedRoles
        }
        try settingsStore.updateChannel(channel, apiKey: keyInput)
      } else {
        createdChannel = try settingsStore.createChannel(
          name: channel.name, providerID: channel.providerID, baseURL: channel.baseURL,
          appID: channel.appID, supportedRoles: channel.supportedRoles,
          availableModels: channel.availableModels, apiKey: keyInput)
        if isChatGPTAccount { inactive.removeAll(); tab = .connection; return }
      }
      dismiss()
    } catch {
      saveError = error.localizedDescription
    }
  }

  private func fetchModels() {
    guard canProbe, !isChatGPTAccount, fetchTask == nil else { return }
    let channel = probeChannel
    let key = keyInput
    modelsHint = nil
    tab = .models
    fetchTask = Task { @MainActor in
      defer { if !Task.isCancelled { fetchTask = nil } }
      do {
        try Task.checkCancellation()
        let fetched = try await settingsStore.fetchModelCatalog(for: channel, draftKey: key)
        try Task.checkCancellation()
        draft.catalog = fetched
        draft.onlySelected = false
        if fetched.isEmpty { modelsHint = "服务商没有返回适合对话的模型。可手动添加模型 ID。" }
      } catch {
        guard !Task.isCancelled else { return }
        modelsHint = Self.catalogFailure(error)
      }
    }
  }

  static func catalogFailure(_ error: Error) -> String {
    // Neither the response body nor an error containing the request URL belongs in the editor.
    switch (error as? HTTPTransportError)?.statusCode {
    case 401: return "密钥验证失败，请在连接设置中检查 API Key。"
    case 403: return "没有目录访问权限，请确认账户授权，或手动添加模型 ID。"
    case 404, 405, 501: return "此地址未提供模型列表，请检查服务地址或手动添加模型 ID。"
    case 429: return "服务商暂时限流，请稍后重试。"
    case let status?: return "获取列表失败（HTTP \(status)），可重试或手动添加模型 ID。"
    default:
      if let urlError = error as? URLError {
        return urlError.code == .timedOut ? "获取列表超时，请稍后重试。" : "无法连接服务商，请检查网络和服务地址。"
      }
      return "未能读取模型列表，请检查服务地址和密钥，或手动添加模型 ID。"
    }
  }

  private func runConnectionTest() {
    guard canProbe, !testModel.isEmpty, !connectionState.isRunning else { return }
    let unsaved = keyInput
    connectionState = .running
    let capturedChannel = probeChannel
    let capturedModel = testModel
    let context = LLMFailureContext(
      feature: .connectionTest, channelID: capturedChannel.id,
      providerID: capturedChannel.providerID, model: capturedModel, baseURL: capturedChannel.baseURL
    )
    probeTask = Task { @MainActor in
      guard !Task.isCancelled else { return }
      let result = await ConnectionTestRunner.run(context: context) {
        try settingsStore.makeLLMClient(forChannel: capturedChannel, model: capturedModel, draftKey: unsaved)
      }
      guard !Task.isCancelled else { return }
      connectionState = result
      probeTask = nil
    }
  }
}
