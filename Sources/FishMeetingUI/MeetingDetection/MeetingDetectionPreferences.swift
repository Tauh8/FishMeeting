import Combine
import Foundation
import FishMeetingCore

/// 会议检测提醒的偏好：总开关（默认开）与用户点过「不再提醒」的 App 家族。
/// 按 App 家族 key 存（`AppIdentity.key`），同时存显示名给设置页列表用；不存 bundle ID 之外的任何内容。
@MainActor
public final class MeetingDetectionPreferencesStore: ObservableObject {
  public enum Key {
    public static let enabled = "fishmeeting.meetingDetection.enabled"
    public static let excludedApps = "fishmeeting.meetingDetection.excludedApps"
  }

  public struct ExcludedApp: Equatable, Identifiable, Sendable {
    public var key: String
    public var name: String
    public var id: String { key }
  }

  enum Feature: String, CaseIterable {
    case muted, webMeetings, lessons, browserDocuments, personalCalls, autoPicture
    var key: String { "fishmeeting.meetingDetection." + rawValue }
    var defaultValue: Bool {
      switch self {
      case .muted, .webMeetings, .lessons, .autoPicture: true
      case .personalCalls, .browserDocuments: false
      }
    }
  }
  @Published private(set) var features: Set<Feature>
  var options: MeetingDetectionOptions { Self.options(for: features) }
  static func options(for features: Set<Feature>) -> MeetingDetectionOptions {
    var value = MeetingDetectionOptions()
    value.muted = features.contains(.muted)
    value.webMeetings = features.contains(.webMeetings)
    value.lessons = features.contains(.lessons)
    value.browserDocuments = features.contains(.browserDocuments)
    value.personalCalls = features.contains(.personalCalls)
    return value
  }
  func set(_ feature: Feature, enabled: Bool) {
    if enabled { features.insert(feature) } else { features.remove(feature) }
    defaults.set(enabled, forKey: feature.key)
  }

  @Published public private(set) var isEnabled: Bool
  /// key → 显示名。
  @Published public private(set) var excludedApps: [String: String]

  private let defaults: UserDefaults

  public init(defaults: UserDefaults = .standard) {
    self.defaults = defaults
    features = Set(Feature.allCases.filter { defaults.object(forKey: $0.key) as? Bool ?? $0.defaultValue })
    isEnabled = defaults.object(forKey: Key.enabled) as? Bool ?? true
    excludedApps = defaults.dictionary(forKey: Key.excludedApps) as? [String: String] ?? [:]
  }

  public var excludedKeys: Set<String> { Set(excludedApps.keys) }

  /// 设置页列表：按名字排序。
  public var excludedList: [ExcludedApp] {
    excludedApps.map { ExcludedApp(key: $0.key, name: $0.value) }
      .sorted { ($0.name, $0.key) < ($1.name, $1.key) }
  }

  public func setEnabled(_ enabled: Bool) {
    guard isEnabled != enabled else { return }
    isEnabled = enabled
    defaults.set(enabled, forKey: Key.enabled)
  }

  public func exclude(key: String, name: String) {
    excludedApps[key] = name
    defaults.set(excludedApps, forKey: Key.excludedApps)
  }

  public func removeExclusion(key: String) {
    guard excludedApps.removeValue(forKey: key) != nil else { return }
    defaults.set(excludedApps, forKey: Key.excludedApps)
  }
}
