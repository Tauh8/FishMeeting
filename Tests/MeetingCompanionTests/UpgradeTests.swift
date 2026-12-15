import Foundation
import SwiftUI
@testable import FishMeetingUI
import Testing
@testable import FishMeetingCore

private func previousRelease() throws -> PreviousRelease {
  let url = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    .appendingPathComponent("Support/PreviousRelease.plist")
  return try PropertyListDecoder().decode(PreviousRelease.self, from: Data(contentsOf: url))
}

@Test func oneDeepSeekConnectionForBothFactoryTasks() throws {
  let registry = ProviderRegistry()
  let config = registry.defaultConfiguration()
  let deepSeek = config.channels.filter { $0.providerID == "deepseek" }
  #expect(deepSeek.count == 1)
  let channel = try #require(deepSeek.first)
  for role in [ProviderRole.minutesLLM, .liveSummaryLLM] {
    #expect(channel.supportedRoles.contains(role))
    #expect(config.selection(for: role)?.channelID == channel.id)
    #expect(registry.defaultChannel(for: role) == channel)
  }
  #expect(Set(config.channels.map(\.id)).count == config.channels.count)
}

@Test func onlyOriginalUnusedDeepSeekRecordIsRemoved() throws {
  let old = try previousRelease()
  let registry = ProviderRegistry()
  var config = registry.defaultConfiguration()
  let live = "d6b50ddc-1b11-5751-8d7a-3718618c52ef"
  let minutes = "097c4732-f1a7-5cdc-9063-658eac24f053"
  let index = try #require(config.channels.firstIndex { $0.providerID == "deepseek" })
  var current = config.channels[index]
  current.id = live
  current.secretReference = "channel.\(live)"
  config.channels[index] = current
  for i in config.roleSelections.indices where config.roleSelections[i].role.isLLMRole {
    config.roleSelections[i].channelID = live
  }
  var idle = current
  idle.id = minutes
  idle.secretReference = "channel.\(minutes)"
  idle.supportedRoles = [.minutesLLM]
  config.channels.append(idle)
  let result = old.consolidateFactoryConnections(config)
  #expect(result.channel(id: minutes) == nil)
  #expect(result.channel(id: live) == current)
  #expect(result.roleSelections == config.roleSelections)
  #expect(old.consolidateFactoryConnections(result) == result)

  var custom = config
  custom.channels[custom.channels.count - 1].availableModels.append("only-on-backup")
  #expect(old.consolidateFactoryConnections(custom) == custom)
  custom = config
  custom.channels[custom.channels.count - 1].id = "independent"
  #expect(old.consolidateFactoryConnections(custom) == custom)
  custom = config
  custom.meetingQASelection = .init(role: .liveSummaryLLM, channelID: minutes, model: "deepseek-flash")
  #expect(old.consolidateFactoryConnections(custom) == custom)
  custom = config
  custom.slowSummarySelection = .init(role: .liveSummaryLLM, channelID: minutes, model: "deepseek-flash")
  #expect(old.consolidateFactoryConnections(custom) == custom)
}

@Test func preferenceAndLibraryUpgradeIsNonDestructiveAndIdempotent() throws {
  let old = try previousRelease()
  let suite = "test-fishmeeting-upgrade-\(UUID().uuidString)"
  let defaults = try #require(UserDefaults(suiteName: suite))
  let manager = FileManager.default
  let home = manager.temporaryDirectory.appendingPathComponent(suite)
  defer { defaults.removePersistentDomain(forName: suite); try? manager.removeItem(at: home) }
  let from = home.appendingPathComponent(old.root).appendingPathComponent("meetings")
  let to = home.appendingPathComponent("FishMeeting/meetings/transcript.txt")
  try manager.createDirectory(at: from, withIntermediateDirectories: true)
  try Data("old".utf8).write(to: from.appendingPathComponent("transcript.txt"))
  try old.copyLibrary(home: home)
  #expect(try Data(contentsOf: to) == Data("old".utf8))
  try Data("new".utf8).write(to: to)
  try old.copyLibrary(home: home)
  #expect(try Data(contentsOf: to) == Data("new".utf8))
  #expect(try Data(contentsOf: from.appendingPathComponent("transcript.txt")) == Data("old".utf8))

  let config = try JSONEncoder().encode(ProviderRegistry().defaultConfiguration())
  defaults.set("existing", forKey: "fishmeeting.appearance")
  old.importPreferences([old.preferencesPrefix + "appearance":"old",
                         old.preferencesPrefix + "nameAlerts.remindersEnabled":true,
                         "provider-configuration":config, "NSWindow":"unrelated",
                         "companion.fileImport.method":"streaming"], into: defaults)
  #expect(defaults.data(forKey: "provider-configuration") == config)
  #expect(defaults.string(forKey: "fishmeeting.appearance") == "existing")
  #expect(defaults.bool(forKey: "fishmeeting.nameAlerts.remindersEnabled"))
  #expect(defaults.string(forKey: "companion.fileImport.method") == "streaming")
  #expect(defaults.string(forKey: "NSWindow") == nil)
  defaults.removeObject(forKey: "provider-configuration")
  old.importPreferences(["provider-configuration":config], into: defaults)
  #expect(defaults.data(forKey: "provider-configuration") == nil)
}


@Test @MainActor func importMethodsFitAsTwoVisibleChoices() throws {
  for method in ExternalRecordingImport.Method.allCases {
    let controls = RecordingMethodTabs(method: .constant(method))
      .padding(12).frame(width: 464).background(Color.white)
      .environment(\.colorScheme, .light)
    let renderer = ImageRenderer(content: controls)
    renderer.scale = 2
    let image = try #require(renderer.cgImage)
    #expect(image.width == 928)
    #expect(image.height == 164)
    if let output = ProcessInfo.processInfo.environment["FISHMEETING_TEST_ARTWORK"] {
      let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])
      try png?.write(to: URL(fileURLWithPath: output).appendingPathComponent(method.rawValue + ".png"))
    }
  }
}
