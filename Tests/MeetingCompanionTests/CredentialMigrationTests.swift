import Foundation
import Security
import Synchronization
import Testing
@testable import FishMeetingCore

private final class UpgradeSource: SecurityItemAccess {
  let items = Mutex<[String: [String: Data]]>([:])
  let attempts = Mutex<[String]>([])
  let denied = Mutex<String?>(nil)
  let onMain = Mutex(false)

  func copyMatching(_ query: CFDictionary, _ result: UnsafeMutablePointer<CFTypeRef?>?) -> OSStatus {
    if Thread.isMainThread { onMain.withLock { $0 = true } }
    let q = query as NSDictionary
    guard let service = q[kSecAttrService] as? String,
          (q[kSecClass] as? String) == (kSecClassGenericPassword as String)
    else { return errSecParam }
    let account = q[kSecAttrAccount] as? String
    attempts.withLock { $0.append(account ?? service) }
    guard let entries = items.withLock({ $0[service] }) else { return errSecItemNotFound }
    if let account {
      guard q[kSecReturnData] as? Bool == true,
            q[kSecMatchLimit] as? String == (kSecMatchLimitOne as String) else { return errSecParam }
      if denied.withLock({ $0 == account }) { return errSecUserCanceled }
      guard let data = entries[account] else { return errSecItemNotFound }
      result?.pointee = data as NSData
    } else {
      guard q[kSecReturnData] == nil, q[kSecReturnAttributes] as? Bool == true,
            q[kSecMatchLimit] as? String == (kSecMatchLimitAll as String) else { return errSecParam }
      result?.pointee = entries.keys.map {
        [kSecAttrService as String: service, kSecAttrAccount as String: $0] as NSDictionary
      } as NSArray
    }
    return errSecSuccess
  }
}

private func temporaryFolder() -> URL {
  FileManager.default.temporaryDirectory.appending(path: "FishCredentials-" + UUID().uuidString)
}

private let login = ChatGPTCredentialRecord(
  issuer: "fixture", subject: "user", email: nil, clientID: "client", hostID: "host",
  idToken: nil, accessToken: "fake-access", refreshToken: "fake-refresh", accessTokenExpiresAt: nil,
  earliestRefreshAt: nil, scopes: [], savedAt: Date(timeIntervalSince1970: 100))

@Test func credentialsImportAllAppEntriesOnceAndPreserveLocalEdits() throws {
  let folder = temporaryFolder(), fm = FileManager.default
  defer { try? fm.removeItem(at: folder) }
  let file = folder.appending(path: "providers.json")
  let api = UpgradeSource(), source = LegacyCredentialReader(security: api)
  let bundle = try JSONEncoder().encode(["live":"bundled", "edited":"old"])
  let chat = try ChatGPTCredentialCoding.encode(login)
  api.items.withLock {
    $0[source.providerService] = [source.bundleAccount: bundle, "live": Data("older".utf8),
                                   "other": Data("separate".utf8)]
    $0[source.chatService] = ["login": chat]
    $0["unrelated"] = ["unrelated": Data("ignored".utf8)]
  }
  try fm.createDirectory(at: folder, withIntermediateDirectories: true)
  try Data(#"{"useKeychain":false,"imported":true,"values":{"edited":"new"}}"#.utf8).write(to: file)
  let store = ProviderCredentials(folder: folder, legacy: source)
  #expect(try store.migrateIfNeeded())
  let calls = api.attempts.withLock { $0 }
  #expect(calls == [source.providerService, source.bundleAccount, "other", source.chatService, "login"])
  for (url, mode) in [(folder, 0o700), (file, 0o600)] {
    let info = try fm.attributesOfItem(atPath: url.path)
    #expect(info[.posixPermissions] as? Int == mode)
  }
  let text = try String(contentsOf: file, encoding: .utf8)
  #expect(text.contains("fake-refresh") && text.contains("separate") && !text.contains("useKeychain"))
  let restart = ProviderCredentials(folder: folder, legacy: source)
  #expect(try restart.migrateIfNeeded(retry: true))
  #expect(try restart.load(account: "live") == "bundled")
  #expect(try restart.load(account: "edited") == "new")
  #expect(try restart.load(account: "other") == "separate")
  #expect(try restart.load(account: "unrelated") == nil)
  let local = LocalChatGPTCredentialStore(credentials: restart)
  #expect(try local.load(account: "login") == login)
  try local.save(login.signedOut(at: Date()), account: "login")
  try local.delete(account: "login")
  try restart.save("newer", account: "live")
  let next = ProviderCredentials(folder: folder, legacy: source)
  #expect(try next.migrateIfNeeded())
  #expect(try LocalChatGPTCredentialStore(credentials: next).load(account: "login") == nil)
  #expect(try next.load(account: "live") == "newer")
  #expect(api.attempts.withLock { $0 } == calls)
}

@Test @MainActor func cancelledUpgradeOnlyRetriesFromSettingsAndDoesNotBlockRecordingKeys() async throws {
  let folder = temporaryFolder(), name = "upgrade-" + UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: name))
  defer { try? FileManager.default.removeItem(at: folder); defaults.removePersistentDomain(forName: name) }
  let api = UpgradeSource(), source = LegacyCredentialReader(security: api)
  let bundle = try JSONEncoder().encode([DoubaoSpeechSynthesis.account: "voice-fake-5678", "edited":"old"])
  api.items.withLock { $0[source.providerService] = [source.bundleAccount: bundle] }
  api.denied.withLock { $0 = source.bundleAccount }
  let store = ProviderCredentials(folder: folder, legacy: source)
  let settings = ProviderSettingsStore(defaults: defaults, secretStore: store)
  let initial = settings.configuration
  _ = try await settings.settingsKeySummary()
  #expect(api.attempts.withLock { $0.isEmpty })
  await settings.migrateLegacyCredentials()
  #expect(settings.credentialImportNotice != nil)
  try store.save("new", account: "edited")
  for _ in 0..<5 {
    settings.refreshCloudTranscriptionReadiness()
    _ = try await settings.settingsKeySummary()
    #expect(try store.load(account: "edited") == "new")
  }
  let restarted = ProviderCredentials(folder: folder, legacy: source)
  #expect(try !restarted.migrateIfNeeded())
  #expect(api.attempts.withLock { $0 } == [source.providerService, source.bundleAccount])
  api.denied.withLock { $0 = nil }
  await settings.migrateLegacyCredentials(retry: true)
  #expect(settings.credentialImportNotice == nil)
  let summary = try await settings.settingsKeySummary()
  #expect(summary.voice == "5678")
  #expect(try store.load(account: "edited") == "new")
  #expect(!api.onMain.withLock { $0 })
  #expect(initial == settings.configuration)
}

@Test func interruptedImportSkipsCopiedEntriesAndHonorsSignOut() throws {
  let folder = temporaryFolder()
  defer { try? FileManager.default.removeItem(at: folder) }
  let api = UpgradeSource(), source = LegacyCredentialReader(security: api)
  let bundle = try JSONEncoder().encode(["api": "saved"])
  let chat = try ChatGPTCredentialCoding.encode(login)
  api.items.withLock {
    $0[source.providerService] = [source.bundleAccount: bundle, "extra": Data("copied".utf8)]
    $0[source.chatService] = ["first":chat, "second":chat]
  }
  api.denied.withLock { $0 = "first" }
  try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
  try Data(#"{"useKeychain":true,"imported":true,"values":{}}"#.utf8)
    .write(to: folder.appending(path: "providers.json"))
  let store = ProviderCredentials(folder: folder, legacy: source)
  #expect(throws: KeychainError.self) { try store.migrateIfNeeded() }
  #expect(try store.load(account: "api") == "saved")
  #expect(try store.load(account: "extra") == "copied")
  try LocalChatGPTCredentialStore(credentials: store).delete(account: "first")
  let restart = ProviderCredentials(folder: folder, legacy: source)
  #expect(try !restart.migrateIfNeeded())
  #expect(try restart.migrateIfNeeded(retry: true))
  let local = LocalChatGPTCredentialStore(credentials: restart)
  #expect(try local.load(account: "first") == nil)
  #expect(try local.load(account: "second") == login)
  for id in [source.bundleAccount, "extra", "first", "second"] {
    #expect(api.attempts.withLock { $0.filter { $0 == id }.count } == 1)
  }
}

@Test func corruptLocalCredentialsAreNeverReplaced() throws {
  let folder = temporaryFolder()
  defer { try? FileManager.default.removeItem(at: folder) }
  let api = UpgradeSource(), source = LegacyCredentialReader(security: api)
  let store = ProviderCredentials(folder: folder, legacy: source)
  let file = folder.appending(path: "providers.json")
  try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
  try Data("damaged".utf8).write(to: file)
  #expect(throws: DecodingError.self) { try store.migrateIfNeeded() }
  #expect(throws: DecodingError.self) { try store.save("other", account: "provider") }
  #expect(try String(contentsOf: file, encoding: .utf8) == "damaged")
  #expect(api.attempts.withLock { $0.isEmpty })
}

@Test func freshInstallOnlyChecksForLegacyMetadataAtFirstLaunch() throws {
  let folder = temporaryFolder()
  defer { try? FileManager.default.removeItem(at: folder) }
  let api = UpgradeSource(), source = LegacyCredentialReader(security: api)
  let store = ProviderCredentials(folder: folder, legacy: source)
  #expect(try store.migrateIfNeeded())
  try store.save("api", account: "new")
  let restarted = ProviderCredentials(folder: folder, legacy: source)
  #expect(try restarted.migrateIfNeeded())
  #expect(try restarted.load(account: "new") == "api")
  #expect(api.attempts.withLock { $0 } == [source.providerService, source.chatService])
}

@Test @MainActor func accountReadBeforePermissionRefreshesAfterImport() async throws {
  let folder = temporaryFolder()
  defer { try? FileManager.default.removeItem(at: folder) }
  let api = UpgradeSource(), source = LegacyCredentialReader(security: api)
  let data = try ChatGPTCredentialCoding.encode(login)
  api.items.withLock { $0[source.chatService] = ["login":data] }
  let store = ProviderCredentials(folder: folder, legacy: source)
  let service = ChatGPTPlanService(store: LocalChatGPTCredentialStore(credentials: store),
                                   openBrowser: { _ in Issue.record("Unexpected sign-in") })
  await service.loadSnapshots(accounts: ["login"])
  #expect(service.snapshots["login"]?.state == .signedOut)
  #expect(try store.migrateIfNeeded())
  await service.refreshAfterImport(accounts: ["login"])
  #expect(service.snapshots["login"]?.state == .signedInWithoutPlan)
  #expect(api.attempts.withLock { $0.filter { $0 == "login" }.count } == 1)
}
