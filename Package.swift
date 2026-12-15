// Public manifest template.
//
// This is the canonical target graph with every verification executable
// removed: Verification/ is test-fixture surface and is not published. The
// exporter checks the package identity, dependency pin, product list and
// Swift language mode against the canonical Package.swift, and then compares
// every surviving target whole -- kind, path, and every other labelled
// argument of the declaration, normalised -- across every PackageDescription
// target spelling, so this template is exactly the canonical graph minus its
// Verification/ targets, before mapping this file to the candidate's
// Package.swift.
// swift-tools-version: 6.0

import Foundation
import PackageDescription

// Keep the upstream SDK names, URLs and verified digests together with their bridge.
let artifactURL = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
  .appendingPathComponent("Dependencies/NativeSpeech/Artifacts.plist")
let artifacts = try PropertyListDecoder().decode([String: String].self, from: Data(contentsOf: artifactURL))

func nativeBinary(_ key: String) -> Target {
  .binaryTarget(name: artifacts[key + "Framework"]!, url: artifacts[key + "URL"]!,
                checksum: artifacts[key + "Checksum"]!)
}

func nativeDependency(_ key: String) -> Target.Dependency {
  .target(name: artifacts[key + "Framework"]!, condition: .when(platforms: [.macOS]))
}

let package = Package(
  name: "FishMeeting",
  platforms: [
    .macOS(.v15)
  ],
  products: [
    .executable(name: "FishMeeting", targets: ["FishMeetingApp"])
  ],
  dependencies: [
    .package(
      url: "https://github.com/k2-fsa/sherpa-onnx",
      revision: "11afbd009a7f8c08f4bcf2fc1b265d0df4670fbf"
    ),
    // 应用内更新。只由 FishMeetingApp 导入;版本锁定,打包脚本核对解析结果与框架哈希。
    .package(url: "https://github.com/sparkle-project/Sparkle", exact: "2.10.0"),
  ],
  targets: [
    .testTarget(name: "MeetingCompanionTests", dependencies: ["FishMeetingCore", "FishMeetingUI"],
                swiftSettings: [.swiftLanguageMode(.v6)]),
    nativeBinary("apm"),
    nativeBinary("transcribe"),
    .target(
      name: "FishMeetingNativeSpeech",
      dependencies: [nativeDependency("apm"), nativeDependency("transcribe")],
      path: "Dependencies/NativeSpeech", exclude: ["Artifacts.plist"]
    ),
    .target(
      name: "FishMeetingCore",
      dependencies: [
        .product(name: "sherpa-onnx", package: "sherpa-onnx"),
        .target(name: "FishMeetingNativeSpeech", condition: .when(platforms: [.macOS])),
      ],
      swiftSettings: [.swiftLanguageMode(.v6)],
      linkerSettings: [
        .linkedFramework("AudioToolbox"),
        .linkedFramework("AVFoundation"),
        .linkedFramework("AVFAudio"),
        .linkedFramework("CoreAudio"),
        .linkedFramework("CoreMedia"),
        .linkedFramework("Security"),
        .linkedFramework("Speech"),
      ]
    ),
    .target(
      name: "FishMeetingUI",
      dependencies: ["FishMeetingCore"],
      swiftSettings: [.swiftLanguageMode(.v6)],
      linkerSettings: [
        .linkedFramework("Carbon")
      ]
    ),
    // 分发包把 Sparkle.framework 放在 Contents/Frameworks。
    .executableTarget(
      name: "FishMeetingApp",
      dependencies: [
        "FishMeetingCore",
        "FishMeetingUI",
        .product(name: "Sparkle", package: "Sparkle"),
      ],
      linkerSettings: [
        .unsafeFlags(["-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks"])
      ]
    ),
  ],
  swiftLanguageModes: [.v5]
)
