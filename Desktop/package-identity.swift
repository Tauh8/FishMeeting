// Local setup only. The maintainer selects one Developer ID certificate in
// setup-macos-release.command. Only an encrypted PKCS#12 goes back to that process.
import Foundation
import Security

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

func package(_ identity: SecIdentity, password: CFString) -> Data {
    var options = SecItemImportExportKeyParameters()
    options.passphrase = Unmanaged.passUnretained(password)
    var encrypted: CFData?
    let status = withExtendedLifetime(password) {
        SecItemExport(identity, .formatPKCS12, [], &options, &encrypted)
    }
    guard status == errSecSuccess, let encrypted else {
        fail("无法导出这张签名证书（\(status)）。可在「钥匙串访问」手动导出后拖入助手。")
    }
    return encrypted as Data
}

guard isatty(STDIN_FILENO) == 0, isatty(STDOUT_FILENO) == 0,
      let line = readLine(), let der = Data(base64Encoded: line),
      let cert = SecCertificateCreateWithData(nil, der as CFData),
      let name = SecCertificateCopySubjectSummary(cert) as String?,
      name.hasPrefix("Developer ID Application: "),
      let password = readLine(), password.count >= 32 else {
    fail("请从 FishMeeting 签名配置助手选择 Developer ID Application 证书。")
}
// Resolve the stored identity, including its keychain-backed certificate.
let query: [CFString: Any] = [
    kSecClass: kSecClassIdentity,
    kSecMatchSubjectContains: name,
    kSecReturnRef: true,
    kSecMatchLimit: kSecMatchLimitAll
]
var result: CFTypeRef?
let status = SecItemCopyMatching(query as CFDictionary, &result)
guard status == errSecSuccess, let identities = result as? [SecIdentity],
      let identity = identities.first(where: { item in
          var stored: SecCertificate?
          guard SecIdentityCopyCertificate(item, &stored) == errSecSuccess, let stored else { return false }
          return SecCertificateCopyData(stored) as Data == der
      }) else {
    fail("无法使用指定证书的私钥（\(status)）。")
}
FileHandle.standardOutput.write(package(identity, password: password as CFString))
