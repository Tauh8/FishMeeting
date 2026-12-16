import Foundation

package struct MinutesTemplate: Codable, Equatable, Sendable {
  package static let styles = ["自动", "决策简报", "课程笔记", "项目复盘"]
  package var style: String = "自动"
  package var instructions: String = ""
  package init(style: String = "自动", instructions: String = "") {
    self.style = style
    self.instructions = String(instructions.prefix(1200))
  }

  private static func key(_ project: String) -> String {
    "FishMeeting.minutesTemplate." + DictionaryStore.folder(project)
  }

  package static func saved(_ project: String, defaults: UserDefaults = .standard) -> Self? {
    guard let data = defaults.data(forKey: key(project)) else { return nil }
    return try? JSONDecoder().decode(Self.self, from: data)
  }

  package static func resolve(project: String?, defaults: UserDefaults = .standard) -> Self {
    if let project = DictionaryStore.project(project), let saved = saved(project, defaults: defaults) { return saved }
    return Self(style: defaults.string(forKey: "FishMeeting.writingStyle") ?? "自动",
                instructions: defaults.string(forKey: "FishMeeting.writingInstructions") ?? "")
  }

  package static func set(_ template: Self?, project: String, defaults: UserDefaults = .standard) {
    guard let name = DictionaryStore.project(project) else { return }
    if let template, let data = try? JSONEncoder().encode(template) { defaults.set(data, forKey: key(name)) }
    else { defaults.removeObject(forKey: key(name)) }
  }

  static let readerGuide = """
    正式纪要供会后快速查阅。coreConclusions 每条 text 先用一个短句概括最终决定，再用中文冒号和一两句解释范围、依据或例外。
    冒号前的短句必须独立说明做什么，不能只写主题或以「为、是、如下」收尾。标题与解释不得相互矛盾，存在例外时不要用「一律、所有」。
    同一问题有多轮讨论时，逐一核对后文的否定、例外和最终回答，anchor 优先选最终确认的发言。涉及具体人名时只写有明确依据的姓名。
    区分外部要求与实际执行口径，数字、单位、条件及否定词不能省略。后续有明确更正时以最终原话为准，旧说法放在 revision。
    仅保留有明确证据的结论。仍有分歧就写进 openQuestions，保留各方观点与分歧所在，避免同时写成定论。
    每条 keyDiscussions 解释一个具体问题的来龙去脉，避免重复结论。未明确承诺的建议不要写成行动项，未说的负责人、日期不填写。
    可在 coreConclusions 或 keyDiscussions 的条目内使用同级 insight 对象。挑选最能解释该条的截图，如图表、流程或页面细节。
    每条最多配一张，同一张全篇只用一次，slide 逐字复制画面索引时间，caption 用一句话点明图中细节。没有直接相关的画面时省略这两个字段。
    """
}
