import Foundation

/// 词典的一行:一个主体,外加它的真实称呼。
///
/// 行语法 `主体=称呼1,称呼2,…`;不含 `=` 的纯词行是术语(示例公司、示例产品名)或没有别称的主体。
/// 例:`张三=三儿,老张,San,Zhang`——右边是**别人真的这么叫**的称呼,
/// **不是 ASR 错写清单**(2026-07-30 用户拍板:错写是机器噪声,无限且不该由人维护;
/// 变种由纪要模型拿着名册+上下文在阅读时推断,存储层只记事实)。
///
/// 用途:①主体与全部称呼都进 ASR 热词(它们都是会被说出口的词);
/// ②纪要/总结提示词注入人物名册,署名统一用主体名;③说话人命名的候选名册。
/// **任何地方都不做转写文本替换。**
///
/// 分隔符同时收半角与全角:这个文件是给中文用户手写的,输入法给出的逗号多半是「，」。
public struct DictionaryEntry: Equatable, Sendable {
  public let canonical: String
  public let appellations: [String]

  public init(canonical: String, appellations: [String] = []) {
    self.canonical = canonical
    self.appellations = appellations
  }

  /// 主体 + 称呼(去重保序),即该条目应进热词的全部词面。
  public var allSpokenForms: [String] {
    var seen = Set<String>()
    return ([canonical] + appellations).filter { seen.insert($0).inserted }
  }

  public static func parse(_ line: String) -> DictionaryEntry? {
    let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !trimmed.isEmpty else { return nil }
    let parts = trimmed.split(separator: "=", maxSplits: 1, omittingEmptySubsequences: false)
    let canonical = parts[0].trimmingCharacters(in: .whitespacesAndNewlines)
    guard !canonical.isEmpty else { return nil }
    guard parts.count == 2 else {
      return DictionaryEntry(canonical: canonical)
    }
    let appellations =
      parts[1]
      .split(whereSeparator: { $0 == "," || $0 == "，" || $0 == "、" })
      .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
      .filter { !$0.isEmpty && $0 != canonical }
    return DictionaryEntry(canonical: canonical, appellations: appellations)
  }

  public static func parseAll(_ lines: [String]) -> [DictionaryEntry] {
    var seen = Set<String>()
    return lines.compactMap(parse).filter { seen.insert($0.canonical).inserted }
  }
}

/// 先预览再保存。单条表单与批量粘贴共用词面检查及原有的纯文本格式。
public struct DictionaryDraft: Sendable {
  public private(set) var lines: [String] = []
  public private(set) var skipped: [String] = []
  public private(set) var issue: String?
  public var canSave: Bool { issue == nil && !lines.isEmpty }

  public init(name: String, aliases: String, existing: [String], editing original: String? = nil) {
    let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !name.isEmpty else { return }
    guard !name.contains("="), !aliases.contains("="),
      !name.contains(where: \.isNewline), !aliases.contains(where: \.isNewline)
    else {
      issue = "请将标准写法和别名分开填写，不要输入等号或换行。"
      return
    }
    if let original, !existing.contains(original) {
      issue = "原词条已被修改或删除，请重新打开。"
      return
    }
    prepare([name + "=" + aliases], existing: existing, editing: original, batch: false)
  }

  public init(batch text: String, existing: [String]) {
    prepare(text.components(separatedBy: .newlines), existing: existing, editing: nil, batch: true)
  }

  private mutating func prepare(
    _ input: [String], existing: [String], editing original: String?, batch: Bool
  ) {
    var owners: [String: String] = [:]
    for line in existing where line != original {
      guard let entry = DictionaryEntry.parse(line) else { continue }
      for form in entry.allSpokenForms { owners[form.lowercased()] = entry.canonical }
    }
    let previous = Set(original.flatMap(DictionaryEntry.parse)?.allSpokenForms.map { $0.lowercased() } ?? [])
    for (index, raw) in input.enumerated() {
      let row = raw.trimmingCharacters(in: .whitespacesAndNewlines)
      if row.isEmpty { continue }
      let prefix = batch ? "第 \(index + 1) 行" : ""
      guard let entry = DictionaryEntry.parse(row), !entry.appellations.contains(where: { $0.contains("=") }) else {
        issue = "\(prefix)请填写标准写法，多个别名用顿号隔开。"
        return
      }
      let name = entry.canonical
      let key = name.lowercased()
      if let owner = owners[key], !previous.contains(key) {
        if batch {
          skipped.append(name)
          continue
        }
        issue = owner.lowercased() == key ? "「\(owner)」已在词典中。" : "「\(name)」已是「\(owner)」的别名。"
        return
      }
      var seen: Set<String> = [key]
      var aliases: [String] = []
      for alias in entry.appellations where seen.insert(alias.lowercased()).inserted {
        if let owner = owners[alias.lowercased()], !previous.contains(alias.lowercased()) {
          issue = "\(prefix)别名「\(alias)」已用于「\(owner)」。"
          return
        }
        aliases.append(alias)
      }
      for form in seen { owners[form] = name }
      lines.append(aliases.isEmpty ? name : name + "=" + aliases.joined(separator: ","))
    }
  }
}
