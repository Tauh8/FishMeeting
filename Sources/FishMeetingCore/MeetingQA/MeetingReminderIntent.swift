import Foundation

/// Only the user's own message can arm or cancel a watch. Never parse transcripts or model answers here.
public enum MeetingReminderIntent: Equatable, Sendable {
  case create(Condition)
  case list
  case cancel(String)
  case help(String)

  public enum Condition: Equatable, Sendable {
    case rollCall
    case myName
    case mention(String)
    case event(String)

    public var title: String {
      switch self {
      case .rollCall: "开始点名"
      case .myName: "叫到我的名字"
      case .mention(let word): "提到「\(word)」"
      case .event(let event): event
      }
    }

    public var usesModel: Bool {
      if case .event = self { return true }
      return false
    }

    func matches(_ text: String, names: NameAlertAliasSet) -> Bool {
      switch self {
      case .rollCall:
        let words = text.replacingOccurrences(of: #"\s+"#, with: "", options: .regularExpression)
        // ASR often inserts a comma after "等会儿". Keep it with the following clause.
        return words.components(separatedBy: CharacterSet(charactersIn: "。！？；.!?;")).contains { sentence in
          guard sentence.matches("点.{0,2}名|考勤|答到|喊到|说到|报到|签到|请回答|应一声|举手|扣[一1]|rollcall|attendance") else { return false }
          let future = #"等[一会下到]|稍后|一会|待会|晚点|过会|下节|分钟后|小时后|课后|下次|明天|如果|假如|要是|比如|有人说|他说|她说|听说|提醒"#
          let negative = #"不[要用会再]?点|没有?点|免点名|取消|不需要|无需|不做|不进行|不用|不准备|不打算|不再|还没|暂时不|并不是|不开始"#
          let unrelated = #"昨天|刚才|上次|已经|点[完过]名|点名[完过表册单制度规]|点名使用|点名了?[吗么]|要不要|忘了|点名批评|点名结束"#
          guard !sentence.matches(future), !sentence.matches(negative), !sentence.matches(unrelated) else { return false }
          let start = #"(^|[，,])(?:好|好的|那|来|我们|老师|现在|开始|要)*点名(?:了|啦|吧|啊|哈|开始)?($|[，,])"#
          let announcement = #"(?:现在|下面|接下来|开始|先|进行|准备|我来|我要|我们来).{0,8}(?:点(?:一下|个)?名|查考勤|考勤签到)|点(?:一下|个)名"#
          let respond = #"(?:点到|叫到|念到|喊到|听到).{0,12}(?:答到|喊到|说到|报到|签到|请回答|应一声|举手|扣[一1])"#
          return sentence.matches(start) || sentence.matches(announcement) || sentence.matches(respond)
            || sentence.matches(#"^(?:rollcall|let'?stakeattendance|takingattendance)"#)
        }
      case .myName: return !names.occurrences(in: text).isEmpty
      case .mention(let word):
        return text.range(of: word, options: [.caseInsensitive, .widthInsensitive]) != nil
      case .event: return false
      }
    }
  }

  public static func parse(_ question: String) -> Self? {
    let text = question.trimmingCharacters(in: .whitespacesAndNewlines)
      .replacingOccurrences(of: #"[。！!？?\s]+$"#, with: "", options: .regularExpression)
    guard text.contains("提醒") || text.contains("通知我") || text.contains("叫我一声") || text.contains("叫我一下") else { return nil }
    if text.matches(#"^(?:帮我|请|请帮我)?(?:列出|查看|看看|查询|我有|现在有|有哪些|还有|正在等|管理|显示|当前|本场|我的).{0,7}提醒(?:列表|有哪些|吗|了什么|有哪些呢)?$|^提醒列表$"#) {
      return .list
    }
    if text.matches(#"^(?:请|帮我|请帮我)?(?:取消|删除|关闭|停止|去掉|清空).{0,80}提醒(?:吧|了)?$|^(?:不用|不必|别|不要)(?:再)?提醒我?了?$"#) {
      let target = text.removing(#"^(?:请帮我|请|帮我)?(?:取消|删除|关闭|停止|去掉|清空|不用再?|不必再?|别再?|不要再?)(?:本场|我的|关于)?"#)
        .removing(#"(?:的)?提醒我?[吧了]?$"#).trimmedCondition
      return .cancel(target)
    }
    guard text.matches(#"提醒(?:一下|下)?我|通知我|叫我(?:一声|一下)|提醒一下|(?:设|加|建|创建|添加|设置)(?:一[条个次]|个)?提醒"#),
      !text.matches(#"^(?:怎么|如何|为什么|为啥|谁|刚才|什么时候|什么是|哪里|请问|解释|总结|翻译|复述|帮我写|他说|她说)|刚刚提醒|谁.{0,6}提醒|刚才说|刚才让|说要提醒|让我提醒|说过要|提醒我(?:了什么|什么|的是|过|了吗)|说[过的]*[「“\"]|能[否不]关闭|别提醒|不[用要必](?:再)?提醒|不要通知|不用通知"#)
    else { return nil }
    let askForEvent = "想在什么情况发生时收到提醒？比如「开始点名时提醒我」或「确定截止日期后提醒我」。"
    guard text.count <= 160, !text.contains("\n") else { return .help("请用一句简短的话描述要等的事件。") }
    let pattern = #"(?:提醒(?:一下|下)?我|通知我|叫我(?:一声|一下)|提醒一下|(?:设|加|建|创建|添加|设置)(?:一[条个次]|个)?提醒)(?:一下|一声|一次)?(?:吧|哦|哈|啊|呀|可以吗|好吗|谢谢|就行|了|吗)?$"#
    let prefix = #"^(?:请帮我|请你|请|麻烦你|麻烦|帮我|你能不能|你能|你可以|能不能|可不可以|可以|能|帮忙|我想让你|我想|待会儿?|等会儿?|一会儿?|稍后|到时候|如果|当|等到|等|要是|一旦|在|只要|[，,、\s])+"#
    var condition = text.removing(prefix)
    let clock = #"^(?:今天|明天|后天|晚上|早上|上午|中午|下午|每隔|过|再过)?\s*[0-9零一二两三四五六七八九十半]+(?:[:：]\d|点(?!名)|分钟|小时|秒|天)|^(?:明天|后天|下周|开会前|会后|散会后|下次开会)"#
    let clockHelp = "只能在本场会议中根据新发言提醒，暂不支持定时或会后提醒。"
    if condition.matches(clock) { return .help(clockHelp) }
    if condition.matches(pattern) {
      condition = condition.removing(pattern)
    } else if condition.matches(#"^(?:提醒(?:一下|下)?我|通知我|设置提醒|添加提醒|设个提醒)"#) {
      condition = condition.removing(#"^(?:提醒(?:一下|下)?我|通知我|设置提醒|添加提醒|设个提醒)(?:一下|一声)?[，,:：\s]*"#).removing(prefix)
    } else { return nil }
    condition = condition.trimmedCondition
      .removing(#"(?:的时候|之后|以后|再|时候|时|后|就|了|请|记得|帮我|麻烦你|要|可以|能不能|给我|[，,、\s])++$"#)
      .trimmedCondition
    guard !condition.isEmpty, !["吗","我","有事","到时候","到时","这件事","这个","有情况"].contains(condition) else {
      return .help(askForEvent)
    }
    if condition.matches(clock) { return .help(clockHelp) }
    if condition.matches(#"^(?:老师|主持人|大家|有人|他们|班长|同学们|要|准备|开始|进行|课堂|上课|快|要是|有|进入|了|到|又|再)*(?:点(?:一下|个)?名|查考勤|考勤点名|点名环节)(?:开始)?$"#) {
      return .create(.rollCall)
    }
    if condition.matches(#"(?:叫到|叫|点到|喊到|念到|提到|点|点名|有人找)我(?:的?名[字]?)?$|我被点名$"#) {
      return .create(.myName)
    }
    let topic = condition.removing(#"^(?:有人|大家|他们|会议|会上|开始|第一次|再次|谁|任何人)*(?:提到|提及|说到|谈到|讲到|聊到|听到|出现|看到关键词|讨论到|开始讨论|讨论|叫到|喊到|点到)(?:了|关键词)?"#).trimmedCondition
    if topic != condition && !topic.isEmpty && topic.count <= 36 &&
        !topic.matches(#"[，,。或]|以及|并且|确定|决定|确认|通过|同意|结束|完成|敲定|定下|超过|低于|是否|什么时候|怎么"#) {
      return .create(.mention(topic))
    }
    guard condition.count <= 100 else { return .help("请把提醒条件缩短到 100 字以内。") }
    return .create(.event(condition))
  }
}

private extension String {
  func removing(_ pattern: String) -> String {
    replacingOccurrences(of: pattern, with: "", options: .regularExpression)
  }
  func matches(_ pattern: String) -> Bool { range(of: pattern, options: [.regularExpression, .caseInsensitive]) != nil }
  var trimmedCondition: String { trimmingCharacters(in: CharacterSet(charactersIn: " ，,。:：「」“”‘’\"、\t")) }
}
