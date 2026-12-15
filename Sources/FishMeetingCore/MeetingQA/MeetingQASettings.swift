import Foundation

public enum MeetingQASettings {
  public static let defaultsKey = "fishmeeting.meetingQA.enabled"
  public static let webSearchDefaultsKey = "fishmeeting.meetingQA.webSearchEnabled"
  /// 右栏上次停留的页签(「记录」/「问答」);缺失 = 「记录」。
  public static let sidebarTabDefaultsKey = "fishmeeting.meetingQA.sidebarTab"

  public static func isEnabled(in defaults: UserDefaults = .standard) -> Bool {
    guard defaults.object(forKey: defaultsKey) != nil else {
      return true
    }
    return defaults.bool(forKey: defaultsKey)
  }

  public static func setEnabled(_ enabled: Bool, in defaults: UserDefaults = .standard) {
    defaults.set(enabled, forKey: defaultsKey)
  }

  public static func allowsWebSearch(in defaults: UserDefaults = .standard) -> Bool {
    defaults.bool(forKey: webSearchDefaultsKey)
  }
}
