import AppKit
import FishMeetingCore
import SwiftUI

/// Keep configured or referenced providers visible. Never delete unused or duplicated records implicitly.
struct ChannelManagementCard: View {
  let registry: ProviderRegistry
  @ObservedObject var settingsStore: ProviderSettingsStore
  let secretDigest: any StoredSecretDigest
  let onEdit: (ProviderChannel) -> Void
  let onCreate: () -> Void

  // 菜单只提出删除请求；确认后仍由 store 检查是否被角色引用。
  @State private var deletionCandidate: ProviderChannel?
  @State private var deletionError: String?

  @State private var showUnused = false

  private var channels: [ProviderChannel] {
    ConnectionManagedProviderPresentation.channels(
      in: settingsStore.configuration.channels,
      registry: registry
    )
  }

  private func active(_ channel: ProviderChannel) -> Bool {
    !settingsStore.channelReferences(id: channel.id).isEmpty ||
      channel.providerID == ChatGPTPlanContract.providerID ||
      secretDigest.exists(slot: .apiKey, forChannel: channel)
  }

  var body: some View {
    let configured = channels.filter(active)
    let unused = channels.filter { !active($0) }
    VStack(alignment: .leading, spacing: Tokens.V1.Space.xs) {
      SettingsFormGroup(
        "模型服务商", hint: "管理 API Key、服务地址和可用模型。"
      ) {
        if configured.isEmpty {
          // 空盒子不画:没有渠道时这一行就是这张表的全部内容。
          SettingsFormRow(labelWidth: .fit, isFirst: true) {
            Text("先添加服务商，再到「默认模型」选择用途。")
              .font(Tokens.V1.Text.body.font)
              .foregroundStyle(Tokens.V1.Color.ink3)
          } content: {
            EmptyView()
          }
        }
        ForEach(Array(configured.enumerated()), id: \.element.id) { index, channel in
          channelRow(channel, isFirst: index == .zero)
        }
      } accessory: {
        Button(action: onCreate) {
          Label("添加服务商", systemImage: "plus")
        }
        .buttonStyle(.v1Outline)
        .runtimeAccessibilityIdentifier("settings.channel.create")
      }
      if !unused.isEmpty {
        DisclosureGroup((secretDigest.isAccessible ? "未配置的连接" : "其他连接") + "（\(unused.count)）", isExpanded: $showUnused) {
          VStack(spacing: 0) {
            ForEach(Array(unused.enumerated()), id: \.element.id) { index, channel in
              channelRow(channel, isFirst: index == 0)
            }
          }
          .background(Tokens.V1.Color.raised, in: RoundedRectangle(cornerRadius: 12))
        }
        .foregroundStyle(Tokens.V1.Color.ink3)
        .padding(.top, 16)
      }
      if let deletionError {
        HintText(text: deletionError)
          .fixedSize(horizontal: false, vertical: true)
      }
      if let migrationFailure = settingsStore.migrationFailureMessage {
        HintText(text: "旧配置迁移失败，已保留原始数据：\(migrationFailure)")
          .fixedSize(horizontal: false, vertical: true)
      }
    }
    .confirmationDialog(
      "删除服务商连接？",
      isPresented: Binding(
        get: { deletionCandidate != nil },
        set: { if !$0 { deletionCandidate = nil } }
      ),
      titleVisibility: .visible, presenting: deletionCandidate
    ) { channel in
      Button("删除", role: .destructive) {
        Task { @MainActor in
          do {
            try await settingsStore.deleteChannel(id: channel.id)
            deletionError = nil
          } catch {
            deletionError = error.localizedDescription
          }
        }
        deletionCandidate = nil
      }
      Button("取消", role: .cancel) { deletionCandidate = nil }
    } message: { channel in
      Text(channel.name)
    }
    .runtimeAccessibilityIdentifier("settings.channels")
    .runtimeAccessibilityIdentifier(
      deletionCandidate == nil
        ? "settings.channel.deletion.closed" : "settings.channel.deletion.pending")
  }

  /// 名称、用途与凭证状态归左侧，编辑和删除靠右；详情仍来自真实配置。
  @ViewBuilder
  private func channelRow(_ channel: ProviderChannel, isFirst: Bool) -> some View {
    let descriptor = registry.providers.first { $0.id == channel.providerID }
    SettingsFormRow(
      labelWidth: .fit,
      value: channelDetail(channel, descriptor: descriptor),
      isFirst: isFirst
    ) {
      HStack(spacing: 12) {
        ProviderLogo(id: channel.providerID, size: 40)
        VStack(alignment: .leading, spacing: Tokens.V1.Space.s2xs) {
          Text(channel.name)
            .font(Tokens.V1.Text.body.font)
            .foregroundStyle(Tokens.V1.Color.ink)
            .lineLimit(1)
          HStack(spacing: Tokens.V1.Space.xs) {
            Text("\(channel.availableModels.count) 个模型")
              .font(Tokens.V1.Text.meta.font).foregroundStyle(Tokens.V1.Color.ink3)
            if descriptor?.authentication == .chatGPTAccount {
              Text("ChatGPT 账户")
                .font(Tokens.V1.Text.meta.font)
                .foregroundStyle(Tokens.V1.Color.ink3)
            } else if descriptor?.requiresAPIKey == true && secretDigest.isAccessible {
              SettingsKeyBadge(suffix: secretDigest.suffix(slot: .apiKey, forChannel: channel))
                .fixedSize()
            }
          }
        }
      }
    } content: {
      Button("编辑") {
        deletionCandidate = nil
        deletionError = nil
        onEdit(channel)
      }
      .buttonStyle(.v1Outline)
      .runtimeAccessibilityIdentifier("settings.channel.edit.\(channel.id)")
      Menu {
        Button("删除", role: .destructive) {
          deletionError = nil
          deletionCandidate = channel
        }
        .foregroundStyle(Tokens.V1.Color.danger)
      } label: {
        Image(systemName: "ellipsis")
          .frame(width: Tokens.V1.Space.sm)
      }
      .menuStyle(.button).menuIndicator(.hidden)
      .buttonStyle(.v1Outline)
      .accessibilityLabel("\(channel.name)选项")
      .runtimeAccessibilityIdentifier("settings.channel.menu.\(channel.id)")
    }
    .runtimeAccessibilityIdentifier("settings.channel.row.\(channel.id)")
  }

  /// 副行:主机 + 谁在用它。渠道名和渠道商名常常一字不差,同名就不再重复一遍。
  private func channelDetail(
    _ channel: ProviderChannel,
    descriptor: ProviderDescriptor?
  ) -> String? {
    let vendor =
      descriptor?.displayName == channel.name ? "" : (descriptor?.displayName ?? channel.providerID)
    let references = settingsStore.channelReferences(id: channel.id)
    let uses = references.map { ref in
      switch ref.lane {
      case .fastSummary: return "即时摘要"
      case .slowSummary: return "话题整理"
      default: return ref.displayName
      }
    }
    let used = uses.isEmpty ? "" : uses.joined(separator: "、")
    let parts = [vendor, ProviderEffectiveSummary.host(from: channel.baseURL), used]
      .filter { !$0.isEmpty }
    return parts.isEmpty ? nil : parts.joined(separator: " · ")
  }
}
