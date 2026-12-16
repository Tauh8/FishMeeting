import Security

/// Used only by the upgrade reader. Normal use, including sign-out, is file-only.
protocol SecurityItemAccess: Sendable {
  func copyMatching(_ query: CFDictionary, _ result: UnsafeMutablePointer<CFTypeRef?>?) -> OSStatus
}

struct SystemSecurityItemAccess: SecurityItemAccess {
  func copyMatching(_ query: CFDictionary, _ result: UnsafeMutablePointer<CFTypeRef?>?) -> OSStatus {
    SecItemCopyMatching(query, result)
  }
}
