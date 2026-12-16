import Foundation
import Security

public protocol ProviderSecretStore: Sendable {
  func save(_ secret: String, account: String) throws
  func contains(account: String) -> Bool
  func load(account: String) throws -> String?
}

public enum KeychainError: LocalizedError {
  case unexpectedStatus(OSStatus)
  case corrupted

  public var errorDescription: String? {
    switch self {
    case .unexpectedStatus(let status):
      if status == errSecUserCanceled || status == errSecAuthFailed || status == errSecInteractionNotAllowed {
        return "旧凭证尚未完成授权。本机已保存的凭证仍可使用。"
      }
      return "旧凭证导入未完成（\(status)）。已保留原记录。"
    case .corrupted:
      return "旧凭证格式异常，已保留原记录。"
    }
  }
}

/// Read-only upgrade source. Only the two service identifiers used by this installation
/// are eligible. Metadata queries never request password data. Each value is fetched
/// individually, after the local store has checked whether it already has that entry.
struct LegacyCredentialReader: Sendable {
  let providerService: String
  let bundleAccount: String
  let chatService: String
  let security: any SecurityItemAccess

  init(security: any SecurityItemAccess = SystemSecurityItemAccess()) {
    let previous = PreviousRelease.migrated
    providerService = previous?.keychainService ?? "com.fishmeeting.provider-api-keys"
    bundleAccount = previous?.keychainAccount ?? "__fishmeeting_all_secrets__"
    chatService = previous?.chatService ?? "com.fishmeeting.chatgpt-plan"
    self.security = security
  }

  private func query(service: String, account: String?) throws -> CFTypeRef? {
    var query: [CFString: Any] = [
      kSecClass: kSecClassGenericPassword, kSecAttrService: service
    ]
    if let account {
      query[kSecAttrAccount] = account
      query[kSecMatchLimit] = kSecMatchLimitOne
      query[kSecReturnData] = true
    } else {
      query[kSecMatchLimit] = kSecMatchLimitAll
      query[kSecReturnAttributes] = true
    }
    var output: CFTypeRef?
    let status = security.copyMatching(query as CFDictionary, &output)
    if status == errSecItemNotFound { return nil }
    guard status == errSecSuccess else { throw KeychainError.unexpectedStatus(status) }
    guard let output else { throw KeychainError.corrupted }
    return output
  }

  private func accounts(in service: String) throws -> Set<String> {
    guard let result = try query(service: service, account: nil) else { return [] }
    guard let rows = result as? [NSDictionary] else { throw KeychainError.corrupted }
    return try Set(rows.map { row in
      guard let account = row[kSecAttrAccount] as? String, !account.isEmpty,
            row[kSecAttrService] as? String == service else { throw KeychainError.corrupted }
      return account
    })
  }

  func providerAccounts() throws -> Set<String> { try accounts(in: providerService) }
  func chatAccounts() throws -> Set<String> { try accounts(in: chatService) }

  func bundle() throws -> [String: String] {
    guard let data = try query(service: providerService, account: bundleAccount) as? Data,
          let values = try? JSONDecoder().decode([String: String].self, from: data)
    else { throw KeychainError.corrupted }
    return values
  }

  func individual(_ account: String) throws -> String {
    guard let data = try query(service: providerService, account: account) as? Data,
          let secret = String(data: data, encoding: .utf8) else { throw KeychainError.corrupted }
    return secret
  }

  func chatRecord(_ account: String) throws -> ChatGPTCredentialRecord {
    try ChatGPTCredentialCoding.validate(account: account)
    guard let data = try query(service: chatService, account: account) as? Data else {
      throw KeychainError.corrupted
    }
    return try ChatGPTCredentialCoding.decode(data)
  }
}
