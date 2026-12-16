import Foundation

public struct MeetingDetectionOptions: Equatable, Sendable {
  public var muted = true
  public var webMeetings = true
  public var lessons = true
  public var browserDocuments = false
  public var personalCalls = false
  public init() {}
}

/// Metadata only, in memory. A page address is reduced to a service label by the
/// browser adapter. Neither window titles nor URLs belong in diagnostics.
public struct MeetingWindowEvidence: Equatable, Sendable, Identifiable {
  public var id: UInt32
  public var pid: Int32
  public var bundle: String
  public var title: String
  public var size: CGSize
  public var site: MeetingSite?

  public init(id: UInt32, pid: Int32, bundle: String, title: String, size: CGSize,
              site: MeetingSite? = nil) {
    self.id = id
    self.pid = pid
    self.bundle = bundle
    self.title = String(title.trimmingCharacters(in: .whitespacesAndNewlines).prefix(512))
    self.size = size
    self.site = site
  }
}

public protocol MeetingWindowProviding: Sendable {
  /// nil means the window list is unavailable. An empty list is a valid observation.
  func windows(for apps: [AppIdentity], allowBrowserDocuments: Bool) -> [MeetingWindowEvidence]?
}

public enum MeetingSite: String, Sendable {
  case google = "Google Meet", zoom = "Zoom", teams = "Microsoft Teams", webex = "Webex"
  case tencent = "腾讯会议", feishu = "飞书会议", dingTalk = "钉钉会议", huawei = "华为云会议"
  case lesson = "在线课堂", conference = "网页会议"

  /// Accept only known hosts and actual room/lesson paths, never a URL embedded in search parameters.
  public static func classify(_ url: URL) -> Self? {
    guard url.scheme?.lowercased() == "https", let host = url.host?.lowercased() else { return nil }
    let path = url.path.lowercased()
    func domain(_ name: String) -> Bool { host == name || host.hasSuffix("." + name) }
    func has(_ parts: String...) -> Bool { parts.contains { path.contains($0) } }
    if host == "meet.google.com", path.range(of: #"^/[a-z]{3}-[a-z]{4}-[a-z]{3}/?$"#,
                                             options: .regularExpression) != nil { return .google }
    if domain("zoom.us") || domain("zoom.com") || domain("zoom.com.cn") {
      return has("/wc/", "/w/") ? .zoom : nil
    }
    if domain("teams.microsoft.com") || domain("teams.live.com") || domain("teams.cloud.microsoft") {
      return has("/meet/", "/meeting/", "/v2/meet", "/meetup-join/") ? .teams : nil
    }
    if domain("webex.com"), has("/meet/", "/join/", "/webappng/") { return .webex }
    if domain("meeting.tencent.com") || domain("voovmeeting.com"), has("/webinar/", "/webapp/", "/meeting/") { return .tencent }
    if domain("feishu.cn") || domain("larksuite.com"), has("/vc/meeting", "/meeting/", "/vc/join") { return .feishu }
    if domain("dingtalk.com"), has("/meeting/", "/conference/") { return .dingTalk }
    if domain("huaweicloud.com"), has("/meeting/", "/webmeeting/") { return .huawei }
    let sites = ["yuketang.cn", "xuetangx.com", "icourse163.org", "chaoxing.com", "zhihuishu.com",
                 "classin.com", "classin.cn", "coursera.org", "edx.org", "udemy.com", "ke.qq.com",
                 "rainclassroom.com", "study.163.com", "icve.com.cn"]
    if sites.contains(where: domain), has("/lesson", "/course/", "/learn/", "/lecture", "/live/",
      "/classroom", "/video", "/studentstudy", "/study", "/task/", "/spoc/learn", "/courseware/") {
      return .lesson
    }
    return nil
  }

  static func fromTitle(_ title: String) -> Self? {
    let t = title.lowercased()
    func contains(_ names: String...) -> Bool { names.contains { t.contains($0) } }
    if contains("google meet", "meet.google.com", "google 视频会议")
        || t.range(of: #"^meet\s*[-–—|·]\s*\S"#, options: .regularExpression) != nil { return .google }
    if contains("zoom meeting", "zoom webinar", "zoom 会议", "zoom会议", "zoom 视频会议") { return .zoom }
    if contains("microsoft teams", "teams 会议", "teams meeting"),
       contains("meeting", "会议", "通话", "webinar", "call |") { return .teams }
    if contains("webex meeting", "webex 会议", "webex webinar") { return .webex }
    if contains("腾讯会议", "voov meeting") { return .tencent }
    if contains("飞书会议", "飞书视频会议", "lark meeting") { return .feishu }
    if contains("钉钉会议", "钉钉视频会议", "dingtalk meeting") { return .dingTalk }
    if contains("华为云会议", "huawei cloud meeting") { return .huawei }
    if contains("雨课堂", "学堂在线", "中国大学mooc", "中国大学 mooc", "超星学习通", "学习通", "智慧树网",
                "classin", "腾讯课堂", "coursera", "edx.org", "udemy", "网易云课堂", "智慧职教",
                "在线课堂", "直播课堂", "课堂直播", "网课直播", "在线授课", "课堂回放", "virtual classroom") { return .lesson }
    if contains("jitsi meet", "正在会议中", "视频会议中", "在线研讨会", "会议直播") { return .conference }
    return nil
  }
}

public enum MeetingClient: Equatable, Sendable {
  case tencent, zoom, feishu, dingTalk, weCom, teams, webex, huawei, browser, classroom, personal, other

  public static func identify(_ app: AppIdentity) -> Self {
    let key = app.key.lowercased()
    if MeetingBrowsers.isBrowser(appKey: key) { return .browser }
    switch key {
    case "com.tencent.meeting", "com.tencent.voovmeeting", "com.tencent.wemeet": return .tencent
    case "us.zoom.xos", "us.zoom.zoom", "cn.zoom.xos": return .zoom
    case "com.electron.lark", "com.bytedance.macos.feishu", "com.bytedance.macos.lark": return .feishu
    case "com.alibaba.dingtalkmac", "com.alibaba.dingtalk": return .dingTalk
    case "com.tencent.weworkmac", "com.tencent.wework": return .weCom
    case "com.microsoft.teams", "com.microsoft.teams2": return .teams
    case "cisco-systems.spark", "com.cisco.webexmeetingsapp", "com.webex.meetingmanager", "com.cisco.webex": return .webex
    case "com.huawei.hwmeeting", "com.huawei.cloudmeeting", "com.huawei.meeting": return .huawei
    case "com.eeo.classin", "com.eeo.classinmac": return .classroom
    case "com.tencent.xinwechat", "com.tencent.qq", "com.apple.facetime", "com.tinyspeck.slackmacgap",
         "com.hnc.discord", "com.apple.avconferenced": return .personal
    default: break
    }
    switch app.displayName.lowercased() {
    case "腾讯会议", "tencentmeeting", "voov meeting": return .tencent
    case "zoom.us", "zoom workplace": return .zoom
    case "飞书", "lark", "feishu": return .feishu
    case "钉钉", "dingtalk": return .dingTalk
    case "企业微信", "wecom": return .weCom
    case "microsoft teams", "microsoft teams (work or school)": return .teams
    case "cisco webex meetings", "webex", "webex meetings": return .webex
    case "华为云会议", "huaweicloud meeting", "huawei cloud meeting", "华为云welink", "welink": return .huawei
    case "classin", "雨课堂", "学习通", "学堂在线", "中国大学mooc": return .classroom
    default: return .other
    }
  }

  var generalOffice: Bool { [.feishu, .dingTalk, .weCom, .teams, .webex].contains(self) }
  func enabled(in options: MeetingDetectionOptions) -> Bool {
    switch self {
    case .personal: return options.personalCalls
    case .classroom: return options.lessons
    case .browser: return options.webMeetings || options.lessons
    default: return true
    }
  }
}

struct MeetingSignal {
  var canStart: Bool
  var windows: [MeetingWindowEvidence] = []
  var label: String?
  var titleBlocked = false

  static func evaluate(app: AppIdentity, duplex: Bool, windows: [MeetingWindowEvidence]?,
                       options: MeetingDetectionOptions) -> Self {
    let client = MeetingClient.identify(app)
    guard client.enabled(in: options) else { return Self(canStart: false, titleBlocked: true) }
    guard let windows, client != .other, client != .personal else {
      return Self(canStart: duplex && (client != .browser || options.webMeetings))
    }
    let owned = windows.filter {
      $0.bundle == app.key && $0.pid > 0 && $0.id > 0 && $0.size.width >= 320 && $0.size.height >= 180
    }
    var matches: [MeetingWindowEvidence] = []
    var ambiguousHome: [MeetingWindowEvidence] = []
    var blocked = false
    for var window in owned {
      let t = window.title.lowercased()
      func has(_ words: String...) -> Bool { words.contains { t.contains($0) } }
      if has("麦克风测试", "音视频设置", "会议首页", "会议准备", "课程详情", "首页 - ", "音频测试",
             "测试音频", "设备设置", "主持人尚未", "会议已取消", "加入等候室", "会前设置", "会议邀请",
             "声音设置", "ready to join", "test meeting", "launch meeting", "join now", "meeting has ended",
             "会前检测", "设备测试", "测试扬声器", "测试麦克风", "音频设置", "视频设置", "加入会议",
             "加入前", "等待加入", "等候室", "会议大厅", "预约会议", "会议列表", "会议已结束", "已离开会议",
             "会议详情", "会前预览", "等待主持人", "尚未开始", "会议设置", "会议预览", "课程列表", "课程首页",
             "课程介绍", "登录", "下载中心", "设备检测", "声音测试", "预览会议", "waiting room", "pre-join",
             "join a meeting", "join meeting", "meeting ended", "test speaker", "audio settings",
             "video settings", "before you join", "meeting lobby", "meeting details", "you left the meeting") {
        blocked = true
        continue
      }
      if client == .browser {
        if ["google meet", "zoom", "腾讯会议", "雨课堂", "学堂在线", "中国大学mooc", "学习通",
            "classin", "microsoft teams", "coursera", "webex"].contains(t), window.site == nil { continue }
        if has(" - youtube", " - 哔哩哔哩", "_哔哩哔哩", "bilibili", " - google search",
               " - google 搜索", "百度搜索", " - bing", "帮助中心", "support.google.com", "官网", "下载 - ",
               "网页版登录", " - 知乎", "如何使用", "使用教程", "官网首页", " - 搜索", "课程搜索") { continue }
        guard let site = window.site ?? MeetingSite.fromTitle(t),
              site == .lesson ? options.lessons : options.webMeetings else { continue }
        window.site = site
      } else {
        let room = has("会议中", "的会议", "视频会议", "语音会议", "视频通话", "屏幕共享", "正在共享", "共享屏幕",
                       "会议号", "会议 id", "研讨会", "组会", "例会", "周会", "直播中", "会议室", "课堂",
                       "meeting in progress", "in a meeting", "meeting |", "meeting -", "webinar", "screen sharing",
                       "video call", "in call", "huddle", "live class")
        let branded: Bool
        switch client {
        case .tencent: branded = has("腾讯会议", "tencent meeting", "voov meeting", "快速会议")
        case .zoom: branded = has("zoom meeting", "zoom webinar", "zoom 会议", "zoom会议")
        case .feishu: branded = has("飞书会议", "lark meeting", "feishu meeting")
        case .dingTalk: branded = has("钉钉会议", "dingtalk meeting")
        case .weCom: branded = has("企微会议", "企业微信会议", "腾讯会议")
        case .teams: branded = has("teams 会议", "teams meeting", "会议 |", "通话 |", "call |")
        case .webex: branded = has("webex meeting", "webex 会议", "webex webinar")
        case .huawei: branded = has("华为云会议", "huawei cloud meeting", "welink meeting")
        case .classroom: branded = has("classin", "上课中", "授课中", "直播", "教室", "课程")
        default: branded = false
        }
        let generic = [app.displayName.lowercased(), "腾讯会议", "华为云会议", "tencent meeting", "voov meeting",
                       "classin", "zoom workplace", "microsoft teams", "webex", "飞书", "钉钉", "企业微信"].contains(t)
        if generic {
          guard !client.generalOffice, branded, window.size.width >= 700, window.size.height >= 390 else { continue }
          if client == .classroom { window.site = .lesson }
          ambiguousHome.append(window)
          continue
        }
        if has("聊天 |", "chat |", "calendar |", "日历 |", "chats |", " - 聊天记录", "聊天记录 - ") {
          blocked = true
          continue
        }
        guard room || branded else { continue }
        if client == .classroom { window.site = .lesson }
      }
      matches.append(window)
    }
    // Some dedicated clients leave the room title equal to the product name.
    // A specific room outranks that window. A lobby or device test vetoes this fallback.
    if matches.isEmpty && !blocked { matches = ambiguousHome }
    if !matches.isEmpty {
      let labels = Set(matches.compactMap { $0.site?.rawValue })
      return Self(canStart: duplex || options.muted, windows: matches,
                  label: labels.count == 1 ? labels.first : nil)
    }
    // Browser audio encompasses all tabs. Two unrelated input/output streams are not proof of a meeting.
    let reject = blocked || (client == .browser && (owned.contains { !$0.title.isEmpty } || !options.webMeetings))
    return Self(canStart: duplex && !reject, titleBlocked: reject)
  }
}
