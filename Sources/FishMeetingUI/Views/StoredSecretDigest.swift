import FishMeetingCore
import SwiftUI

/// 设置页读取「已存凭证」的唯一通道。
///
/// 真实实现只读本机凭证摘要。预览与验证注入内存桩。
/// 凭证明文永远不经过这层——只出「存没存」和「末四位」两种非敏感摘要。
@MainActor
public protocol StoredSecretDigest: Sendable {
  var isAccessible: Bool { get }
  func exists(slot: ProviderSecretSlot, for binding: RoleProviderBinding) -> Bool
  /// 已保存密钥的末四位;没存或读不到时返回 nil。
  func suffix(slot: ProviderSecretSlot, for binding: RoleProviderBinding) -> String?
  /// 渠道上下文(渠道管理区):渠道可能尚未被任何角色引用,不能借绑定坐标查询。
  func exists(slot: ProviderSecretSlot, forChannel channel: ProviderChannel) -> Bool
  func suffix(slot: ProviderSecretSlot, forChannel channel: ProviderChannel) -> String?
}

public extension StoredSecretDigest {
  var isAccessible: Bool { true }
}

/// SwiftUI 重绘期间只查内存中已脱敏的尾号，不调用 Security.framework。
struct SettingsKeyDigest: StoredSecretDigest {
  let summary: ProviderSettingsStore.SettingsKeySummary?
  var isAccessible: Bool { summary != nil }

  func exists(slot: ProviderSecretSlot, for binding: RoleProviderBinding) -> Bool {
    suffix(slot: slot, for: binding) != nil
  }

  func suffix(slot: ProviderSecretSlot, for binding: RoleProviderBinding) -> String? {
    guard slot == .apiKey, binding == ExternalRecordingImport.speechBinding else { return nil }
    return summary?.speech
  }

  func exists(slot: ProviderSecretSlot, forChannel channel: ProviderChannel) -> Bool {
    suffix(slot: slot, forChannel: channel) != nil
  }

  func suffix(slot: ProviderSecretSlot, forChannel channel: ProviderChannel) -> String? {
    slot == .apiKey ? summary?.channels[channel.id] : nil
  }
}

/// 内存桩:验证程序与预览用。构造它不会读取本机凭证文件。
///
/// 只需要末四位——这本来就是界面上唯一会显示的部分,桩里不需要、也不该出现完整凭证。
public struct InMemorySecretDigest: StoredSecretDigest {
  private let suffixes: [String: String]

  /// - Parameter suffixes: 槽位 → 末四位。缺席的槽位一律视作「没存」。
  public init(suffixes: [ProviderSecretSlot: String] = [:]) {
    self.suffixes = Dictionary(
      uniqueKeysWithValues: suffixes.map { ($0.key.rawValue, $0.value) }
    )
  }

  public func exists(slot: ProviderSecretSlot, for binding: RoleProviderBinding) -> Bool {
    suffixes[slot.rawValue] != nil
  }

  public func suffix(slot: ProviderSecretSlot, for binding: RoleProviderBinding) -> String? {
    suffixes[slot.rawValue]
  }

  public func exists(slot: ProviderSecretSlot, forChannel channel: ProviderChannel) -> Bool {
    suffixes[slot.rawValue] != nil
  }

  public func suffix(slot: ProviderSecretSlot, forChannel channel: ProviderChannel) -> String? {
    suffixes[slot.rawValue]
  }
}
