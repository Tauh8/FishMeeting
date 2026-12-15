import Foundation
import Testing
@testable import FishMeetingUI

@Test func updatesRequireVerifiedRelease() throws {
  let url = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    .appendingPathComponent("Support/MeetingCompanion-Info.plist")
  let info = try #require(try PropertyListSerialization.propertyList(
    from: Data(contentsOf: url), format: nil) as? [String: Any])
  #expect(AppUpdatePolicy.isEnabled(infoDictionary: info, isDebugBuild: false))
  #expect(!AppUpdatePolicy.isEnabled(infoDictionary: info, isDebugBuild: true))
  #expect(info["SUScheduledCheckInterval"] as? Int == 3600)
  #expect(info["SUEnableAutomaticChecks"] as? Bool == true)
  for key in ["SURequireSignedFeed", "SUSignedFeedFailureExpirationInterval",
              "SUVerifyUpdateBeforeExtraction", "SUPublicEDKey", "SUFeedURL"] {
    var invalid = info
    invalid.removeValue(forKey: key)
    #expect(!AppUpdatePolicy.isEnabled(infoDictionary: invalid, isDebugBuild: false))
  }
}

@Test func reminderOnlyDefersScheduledChecksForThisBuild() throws {
  let suite = UUID().uuidString
  let prefs = try #require(UserDefaults(suiteName: suite))
  defer { prefs.removePersistentDomain(forName: suite) }
  let now = Date()
  AppUpdatePolicy.remindTomorrow(build: "42", now: now, defaults: prefs)
  #expect(AppUpdatePolicy.shouldDefer(build: "42", manual: false, now: now, defaults: prefs))
  #expect(!AppUpdatePolicy.shouldDefer(build: "42", manual: true, now: now, defaults: prefs))
  #expect(!AppUpdatePolicy.shouldDefer(build: "43", manual: false, now: now, defaults: prefs))
  #expect(!AppUpdatePolicy.shouldDefer(build: "42", manual: false,
      now: now.addingTimeInterval(26 * 3600), defaults: prefs))
}
