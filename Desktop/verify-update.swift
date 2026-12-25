// Verify the final DMG against the key embedded in existing FishMeeting clients.
import CryptoKit
import Foundation

let args = CommandLine.arguments
guard args.count == 4, let key = Data(base64Encoded: args[1]),
      let signature = Data(base64Encoded: args[3]) else { exit(2) }
let archive = try Data(contentsOf: URL(fileURLWithPath: args[2]), options: .mappedIfSafe)
let verifier = try Curve25519.Signing.PublicKey(rawRepresentation: key)
guard verifier.isValidSignature(signature, for: archive) else {
    FileHandle.standardError.write(Data("Sparkle signature does not match SUPublicEDKey\n".utf8))
    exit(1)
}
