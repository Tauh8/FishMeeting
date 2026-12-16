import Foundation

/// One local JSON file for FishMeeting's provider keys and its own account records.
/// State and read-modify-write sequences are protected by lock. The legacy reader
/// never runs while this lock is held, even if macOS is asking for authorization.
public final class ProviderCredentials: ProviderSecretStore, @unchecked Sendable {
  public static let shared = ProviderCredentials(
    folder: URL.applicationSupportDirectory.appending(path: "FishMeeting/Credentials"))

  private enum Migration: String, Codable { case pending, complete }
  private struct Document: Codable, Equatable {
    var values: [String: String] = [:]
    var chat: [String: ChatGPTCredentialRecord] = [:]
    var migration: Migration?
    var bundleImported = false
    var removedAccounts = Set<String>()

    init() {}

    private enum CodingKeys: CodingKey { case values, chat, migration, bundleImported, removedAccounts }

    init(from decoder: Decoder) throws {
      let c = try decoder.container(keyedBy: CodingKeys.self)
      values = try c.decode([String: String].self, forKey: .values)
      chat = try c.decodeIfPresent([String: ChatGPTCredentialRecord].self, forKey: .chat) ?? [:]
      migration = try c.decodeIfPresent(Migration.self, forKey: .migration)
      removedAccounts = try c.decodeIfPresent(Set<String>.self, forKey: .removedAccounts) ?? []
      // The old "imported" flag could also mean the user skipped importing and
      // entered a new value. Only a verified checkpoint can skip the bundle.
      bundleImported = try c.decodeIfPresent(Bool.self, forKey: .bundleImported) ?? false
    }
  }

  private let lock = NSLock()
  private let folder: URL
  private let legacy: LegacyCredentialReader
  private var file: URL { folder.appending(path: "providers.json") }
  private var cache: Document?
  private var migrating = false

  init(folder: URL, legacy: LegacyCredentialReader = .init()) {
    self.folder = folder
    self.legacy = legacy
  }

  private func document() throws -> Document {
    if let cache { return cache }
    let doc: Document
    do { doc = try JSONDecoder().decode(Document.self, from: Data(contentsOf: file)) }
    catch CocoaError.fileReadNoSuchFile { doc = Document() }
    cache = doc
    return doc
  }

  private func commit(_ doc: Document) throws {
    let manager = FileManager.default
    try manager.createDirectory(at: folder, withIntermediateDirectories: true,
                                attributes: [.posixPermissions: 0o700])
    let info = try folder.resourceValues(forKeys: [.isSymbolicLinkKey, .isDirectoryKey])
    guard info.isDirectory == true, info.isSymbolicLink == false else { throw CocoaError(.fileWriteNoPermission) }
    try manager.setAttributes([.posixPermissions: 0o700], ofItemAtPath: folder.path)
    let tmp = folder.appending(path: UUID().uuidString)
    defer { try? manager.removeItem(at: tmp) }
    let data = try JSONEncoder().encode(doc)
    try data.write(to: tmp, options: .withoutOverwriting)
    try manager.setAttributes([.posixPermissions: 0o600], ofItemAtPath: tmp.path)
    guard try JSONDecoder().decode(Document.self, from: Data(contentsOf: tmp)) == doc,
          rename(tmp.path, file.path) == 0 else { throw CocoaError(.fileWriteUnknown) }
    cache = doc
  }

  private func update(_ change: (inout Document) -> Void) throws {
    try lock.withLock {
      var doc = try document()
      change(&doc)
      try commit(doc)
    }
  }

  public func load(account: String) throws -> String? {
    try lock.withLock { try document().values[account] }
  }

  public func contains(account: String) -> Bool { (try? load(account: account)) != nil }

  public func save(_ secret: String, account: String) throws {
    try update { $0.values[account] = secret }
  }

  fileprivate func chatRecord(_ account: String) throws -> ChatGPTCredentialRecord? {
    try lock.withLock { try document().chat[account] }
  }

  fileprivate func setChat(_ record: ChatGPTCredentialRecord?, account: String) throws {
    try update { doc in
      doc.chat[account] = record
      if record == nil && doc.migration != .complete { doc.removedAccounts.insert(account) }
    }
  }

  /// Startup attempts migration once. A cancellation, interrupted import or denied
  /// read requires an explicit retry. The checkpoint travels with the data, so
  /// a retry only asks for entries that have not been copied successfully.
  @discardableResult
  func migrateIfNeeded(retry: Bool = false) throws -> Bool {
    let shouldRun = try lock.withLock {
      var doc = try document()
      guard doc.migration != .complete, !migrating, retry || doc.migration == nil else { return false }
      doc.migration = .pending
      try commit(doc)
      migrating = true
      return true
    }
    guard shouldRun else { return try lock.withLock { try document().migration == .complete } }
    defer { lock.withLock { migrating = false } }

    let accounts = try legacy.providerAccounts()
    let needsBundle = try lock.withLock { try !document().bundleImported }
    if needsBundle, accounts.contains(legacy.bundleAccount) {
      let values = try legacy.bundle()
      try update {
        $0.values.merge(values) { local, _ in local }
        $0.bundleImported = true
      }
    }
    for account in accounts.sorted() where account != legacy.bundleAccount {
      guard try load(account: account) == nil else { continue }
      let value = try legacy.individual(account)
      try update { if $0.values[account] == nil { $0.values[account] = value } }
    }
    for account in try legacy.chatAccounts().sorted() {
      let missing = try lock.withLock {
        let doc = try document()
        return doc.chat[account] == nil && !doc.removedAccounts.contains(account)
      }
      guard missing else { continue }
      let record = try legacy.chatRecord(account)
      try update {
        if $0.chat[account] == nil && !$0.removedAccounts.contains(account) {
          $0.chat[account] = record
        }
      }
    }
    try update {
      $0.migration = .complete
      $0.removedAccounts = []
    }
    return true
  }
}

/// OAuth and provider credentials have separate namespaces in the same local document.
public struct LocalChatGPTCredentialStore: ChatGPTCredentialStore {
  private let credentials: ProviderCredentials

  public init(credentials: ProviderCredentials = .shared) { self.credentials = credentials }

  public func load(account: String) throws -> ChatGPTCredentialRecord? {
    try ChatGPTCredentialCoding.validate(account: account)
    return try credentials.chatRecord(account)
  }

  public func save(_ record: ChatGPTCredentialRecord, account: String) throws {
    try ChatGPTCredentialCoding.validate(account: account)
    try credentials.setChat(record, account: account)
  }

  public func delete(account: String) throws {
    try ChatGPTCredentialCoding.validate(account: account)
    try credentials.setChat(nil, account: account)
  }
}
