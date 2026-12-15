import Foundation
import SQLite3

public enum AssistantMode: String, CaseIterable, Sendable {
  case automatic = "自动", quick = "快速", deep = "深入"
}

public struct AssistantScope: Sendable, Equatable {
  public var mode: AssistantMode = .automatic
  public var project = false
  public var profile = ""
  public var slideMS: Int?
  public var focus: Double?
  /// Automatic jobs can only read the current meeting and never join the chat history.
  public enum Job: Sendable { case chat, mention, review }
  public var job: Job = .chat
  public init() {}
}

enum AssistantRetrieval {
  static func select(_ rows: [TranscriptSegment], query: String, at now: Double,
    scope: AssistantScope) -> [TranscriptSegment] {
    guard let last = rows.last else { return [] }
    let end = max(now, last.t1)
    if scope.job == .mention {
      return rows.filter { $0.t1 >= end - 90 && $0.t0 <= end }
    }
    let deep = scope.mode == .deep || scope.job == .review ||
      (scope.mode == .automatic && ["整场","总结","对比","风险","矛盾","所有","决策","梳理","待办"].contains(where: query.contains))
    let budget = deep ? 30_000 : scope.mode == .quick ? 3_000 : 9_000
    let center = scope.focus ?? scope.slideMS.map { Double($0) / 1000 }
    if center == nil, let match = query.firstMatch(of: /(?:最近|过去|刚才|近)\s*(\d{1,3})\s*(分钟|秒)/),
      let count = Double(match.1) {
      return rows.filter { $0.t1 >= end - count * (match.2 == "秒" ? 1 : 60) }
    }
    let labels = Set(rows.map(\.speakerLabel)).filter { $0.count > 1 && query.contains($0) }
    let recent = ["刚才","刚刚","现在","刚才说到","正在"].contains(where: query.contains)
    if recent && !deep && center == nil && labels.isEmpty {
      return rows.filter { $0.t1 >= end - 120 }
    }
    if rows.reduce(0, { $0 + $1.text.utf8.count + 24 }) <= budget && center == nil { return rows }
    var remaining = budget
    var chosen = Set<Int>()
    func take(_ i: Int) {
      guard rows.indices.contains(i), remaining > 0, chosen.insert(i).inserted else { return }
      remaining -= rows[i].text.count + rows[i].speakerLabel.count + 16
    }
    if let center {
      for i in rows.indices.sorted(by: { abs(rows[$0].t0 - center) < abs(rows[$1].t0 - center) })
        where abs(rows[i].t0 - center) < 65 { take(i) }
    }
    for i in rows.indices.reversed().prefix(4) { take(i) }
    for i in rows.indices.reversed() where labels.contains(rows[i].speakerLabel) && remaining > budget / 2 { take(i) }
    if remaining > 0 {
      for i in hits(rows, query: query) where remaining > budget / 4 {
        take(i); take(i - 1); take(i + 1)
      }
    }
    if deep {
      // Sample across the whole timeline even when the question has no literal keyword.
      for i in stride(from: 0, to: rows.count, by: max(1, rows.count / 150)) { take(i) }
    }
    for i in rows.indices.reversed() where remaining > 0 { take(i) }
    return chosen.sorted().map { rows[$0] }
  }

  // Short-lived FTS index over allowed rows only. Bigrams also work without a Chinese tokenizer.
  private static func terms(_ text: String) -> [String] {
    let normalized = text.lowercased().split { !$0.isLetter && !$0.isNumber }
    return normalized.flatMap { word -> [String] in
      if word.utf8.allSatisfy({ $0 < 128 }) { return [String(word)] }
      return zip(word, word.dropFirst()).map { String($0) + String($1) }
    }
  }

  private static func hits(_ rows: [TranscriptSegment], query: String) -> [Int] {
    let keys = Set(terms(String(query.prefix(180))))
    guard !keys.isEmpty else { return [] }
    var db: OpaquePointer?
    defer { sqlite3_close(db) }
    guard sqlite3_open(":memory:", &db) == SQLITE_OK,
      sqlite3_exec(db, "CREATE VIRTUAL TABLE words USING fts5(content)", nil, nil, nil) == SQLITE_OK
    else { return rows.indices.filter { !keys.isDisjoint(with: terms(rows[$0].text)) } }
    var insert: OpaquePointer?
    defer { sqlite3_finalize(insert) }
    guard sqlite3_prepare_v2(db, "INSERT INTO words(rowid, content) VALUES (?,?)", -1, &insert, nil) == SQLITE_OK else { return [] }
    for i in rows.indices {
      let text = rows[i].text.lowercased()
      let matches = keys.filter { text.contains($0) }
      guard !matches.isEmpty else { continue }
      sqlite3_reset(insert)
      sqlite3_bind_int64(insert, 1, Int64(i))
      sqlite3_bind_text(insert, 2, matches.joined(separator: " "), -1, unsafeBitCast(-1, to: sqlite3_destructor_type.self))
      sqlite3_step(insert)
    }
    var ranked: OpaquePointer?
    defer { sqlite3_finalize(ranked) }
    let sql = "SELECT rowid FROM words WHERE words MATCH ? ORDER BY rank, rowid DESC LIMIT 100"
    guard sqlite3_prepare_v2(db, sql, -1, &ranked, nil) == SQLITE_OK else { return [] }
    let pattern = keys.map { "\"\($0)\"" }.joined(separator: " OR ")
    sqlite3_bind_text(ranked, 1, pattern, -1, unsafeBitCast(-1, to: sqlite3_destructor_type.self))
    var result: [Int] = []
    while sqlite3_step(ranked) == SQLITE_ROW { result.append(Int(sqlite3_column_int64(ranked, 0))) }
    return result
  }
}

public struct AssistantSlide: Identifiable, Sendable {
  public let id: Int
  public let url: URL
  public var label: String { MeetingQATimeLabel.format(Double(id) / 1000) }

  public static func list(_ directory: URL, store: MeetingStore = MeetingStore()) -> [Self] {
    guard let metadata = try? store.read(from: MeetingPaths(directory: directory)) else { return [] }
    return MeetingSlides.pages(directory, excluded: metadata.excludedRanges ?? [])
      .map { Self(id: $0.ms, url: $0.url) }
  }

  static func image(_ id: Int, paths: MeetingPaths?, store: MeetingStore) throws -> Data {
    guard let paths, let metadata = try? store.read(from: paths),
      let page = MeetingSlides.pages(paths.directory, excluded: metadata.excludedRanges ?? []).first(where: { $0.ms == id })
    else { throw MeetingQAServiceError.missingSlide }
    return try MeetingSlides.sheet([page]).jpeg
  }
}
