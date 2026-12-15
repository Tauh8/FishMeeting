import Foundation

/// The old app identifiers are migration data, never used as new installation defaults.
struct PreviousRelease: Decodable, Sendable {
  let bundleID: String
  let root: String
  let preferencesPrefix: String
  let keychainService: String
  let keychainAccount: String
  let chatService: String
  let modelReceipt: String

  static let packaged: Self? = {
    guard let url = Bundle.main.url(forResource: "PreviousRelease", withExtension: "plist"),
          let data = try? Data(contentsOf: url) else { return nil }
    return try? PropertyListDecoder().decode(Self.self, from: data)
  }()
  static let migratedKey = "fishmeeting.upgrade.v1"
  static var migrated: Self? {
    UserDefaults.standard.bool(forKey: migratedKey) ? packaged : nil
  }

  func importPreferences(_ previous: [String: Any], into defaults: UserDefaults) {
    guard !defaults.bool(forKey: Self.migratedKey), !previous.isEmpty else { return }
    for (key, value) in previous {
      let name: String
      if key.hasPrefix(preferencesPrefix) {
        name = "fishmeeting." + key.dropFirst(preferencesPrefix.count)
      } else if key.hasPrefix("fishmeeting.") || key.hasPrefix("doubao.") ||
                  key.hasPrefix("companion.") || key == "provider-configuration" {
        name = key
      } else { continue }
      if defaults.object(forKey: name) == nil { defaults.set(value, forKey: name) }
    }
    defaults.set(true, forKey: Self.migratedKey)
  }

  /// Only retire one of the original factory records after the active one already covers
  /// all its roles and models. Independently created channels, even with identical names,
  /// have other IDs. No keychain item is changed or removed during this migration.
  func consolidateFactoryConnections(_ saved: ProviderConfiguration) -> ProviderConfiguration {
    guard saved.legacyBindings == nil else { return saved }
    let references = Set(saved.roleSelections.map(\.channelID) +
      [saved.slowSummarySelection?.channelID, saved.meetingQASelection?.channelID].compactMap { $0 })
    let factory = saved.channels.filter { channel in
      guard channel.providerID == "deepseek", channel.name == "DeepSeek",
            channel.baseURL == "https://api.deepseek.com/v1",
            channel.appID.isEmpty, channel.legacySecretAccountBase == nil,
            channel.secretReference == "channel.\(channel.id)" else { return false }
      return [ProviderRole.liveSummaryLLM, .minutesLLM].contains { role in
        channel.id == ProviderChannel.deterministicID(
          seed: "\(preferencesPrefix)default-channel.v1|\(role.rawValue)|deepseek|\(channel.baseURL)")
      }
    }
    guard factory.count == 2,
          let active = factory.first(where: { references.contains($0.id) }),
          let idle = factory.first(where: { !references.contains($0.id) }),
          active.supportedRoles.isSuperset(of: idle.supportedRoles),
          Set(active.availableModels).isSuperset(of: idle.availableModels),
          idle.supportedReasoningLevels == nil, idle.modelDisplayNames == nil,
          idle.modelReasoningLevels == nil else { return saved }
    var result = saved
    result.channels.removeAll { $0.id == idle.id }
    return result
  }

  /// Stage a local copy on the same filesystem. The previous app can still use its
  /// own library. Never merge directories, replace a user's library or import twice.
  func copyLibrary(home: URL, manager: FileManager = .default) throws {
    let previous = home.appendingPathComponent(root, isDirectory: true)
    let current = home.appendingPathComponent("FishMeeting", isDirectory: true)
    guard manager.fileExists(atPath: previous.path), !manager.fileExists(atPath: current.path) else { return }
    let attributes = try previous.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
    guard attributes.isDirectory == true, attributes.isSymbolicLink != true else {
      throw CocoaError(.fileReadUnsupportedScheme)
    }
    let staging = home.appendingPathComponent(".fishmeeting-upgrade-\(UUID().uuidString)", isDirectory: true)
    defer { try? manager.removeItem(at: staging) }
    try manager.copyItem(at: previous, to: staging)
    let oldReceipt = staging.appendingPathComponent("models").appendingPathComponent(modelReceipt)
    if manager.fileExists(atPath: oldReceipt.path) {
      let newReceipt = oldReceipt.deletingLastPathComponent().appendingPathComponent(".fishmeeting-installations.json")
      if !manager.fileExists(atPath: newReceipt.path) { try manager.moveItem(at: oldReceipt, to: newReceipt) }
    }
    try manager.moveItem(at: staging, to: current)
  }
}

public enum FishMeetingUpgrade {
  public static let bundleID = "local.fishmeeting.meeting-companion"

  /// Run before diagnostics and retention create files in the new library.
  public static func prepare() throws {
    guard Bundle.main.bundleIdentifier == bundleID, let old = PreviousRelease.packaged else { return }
    let defaults = UserDefaults.standard
    guard !defaults.bool(forKey: PreviousRelease.migratedKey),
          let previous = defaults.persistentDomain(forName: old.bundleID),
          !previous.isEmpty else { return }
    try old.copyLibrary(home: FileManager.default.homeDirectoryForCurrentUser)
    old.importPreferences(previous, into: defaults)
  }
}
