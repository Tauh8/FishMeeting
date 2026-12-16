import CryptoKit
import Foundation

public final class DictionaryStore: @unchecked Sendable {
  public let fileURL: URL

  private let fileManager: FileManager
  // The page, transcription and minutes use independent store instances.
  private static let lock = NSRecursiveLock()
  private let projectName: String?
  private let rootFile: URL

  public init(
    fileURL: URL = DictionaryStore.defaultFileURL(),
    fileManager: FileManager = .default
  ) {
    self.projectName = nil
    self.rootFile = fileURL
    self.fileURL = fileURL
    self.fileManager = fileManager
  }

  private init(root: DictionaryStore, projectName: String) {
    self.projectName = projectName
    self.rootFile = root.rootFile
    self.fileManager = root.fileManager
    self.fileURL = root.directory.appendingPathComponent(Self.folder(projectName), isDirectory: true)
      .appendingPathComponent(root.rootFile.lastPathComponent)
  }

  public static func defaultFileURL(
    fileManager: FileManager = .default
  ) -> URL {
    fileManager.homeDirectoryForCurrentUser
      .appendingPathComponent("FishMeeting", isDirectory: true)
      .appendingPathComponent("词典.txt")
  }

  /// 解析为主体条目(主体=称呼 语法;纯词行=术语/无别称主体)。
  public func loadEntries() throws -> [DictionaryEntry] {
    DictionaryEntry.parseAll(try load())
  }

  public func load() throws -> [String] {
    try synchronized { try readWords() }
  }

  private func readWords() throws -> [String] {
    guard fileManager.fileExists(atPath: fileURL.path) else { return [] }
    return Self.normalized(
      try String(contentsOf: fileURL, encoding: .utf8).components(separatedBy: .newlines)
    )
  }

  public func save(_ words: [String]) throws {
    try save(words, ifUnchanged: nil)
  }

  /// 打开表单后，用户仍然可以在外部修改词典。先核对快照，避免用旧列表覆盖新内容。
  public func save(_ words: [String], ifUnchanged snapshot: [String]?) throws {
    try synchronized {
      if let snapshot, try readWords() != snapshot { throw Conflict() }
      let normalized = Self.normalized(words)
      try fileManager.createDirectory(
        at: fileURL.deletingLastPathComponent(),
        withIntermediateDirectories: true
      )
      if let projectName {
        let descriptor = fileURL.deletingLastPathComponent().appendingPathComponent("project.txt")
        if !fileManager.fileExists(atPath: descriptor.path) {
          try Data(projectName.utf8).write(to: descriptor, options: .atomic)
        }
      }
      let content = normalized.isEmpty ? "" : normalized.joined(separator: "\n") + "\n"
      try Data(content.utf8).write(to: fileURL, options: .atomic)
    }
  }

  public struct Conflict: LocalizedError {
    public init() {}
    public var errorDescription: String? { "词典已在其他地方修改。已刷新列表，请核对后再保存。" }
  }

  private static func normalized(_ words: [String]) -> [String] {
    var seen: Set<String> = []
    return words.flatMap { $0.components(separatedBy: .newlines) }.compactMap { word in
      let trimmed = word.trimmingCharacters(in: .whitespacesAndNewlines)
      guard !trimmed.isEmpty, seen.insert(trimmed).inserted else {
        return nil
      }
      return trimmed
    }
  }

  private func synchronized<T>(_ work: () throws -> T) rethrows -> T {
    Self.lock.lock()
    defer { Self.lock.unlock() }
    return try work()
  }
}

extension DictionaryStore {
  public static func project(_ name: String?) -> String? {
    guard let name = name?.trimmingCharacters(in: .whitespacesAndNewlines),
      !name.isEmpty, name != "未标注" else { return nil }
    return name.precomposedStringWithCanonicalMapping
  }

  public static func projectKey(_ name: String?) -> String {
    project(name)?.lowercased() ?? ""
  }

  private var directory: URL {
    rootFile.deletingLastPathComponent().appendingPathComponent("项目词典", isDirectory: true)
  }

  // Project names can contain path separators. Never use them as file paths.
  static func folder(_ name: String) -> String {
    SHA256.hash(data: Data(projectKey(name).utf8)).map { String(format: "%02x", $0) }.joined()
  }

  /// Editable words in one scope. The default file stays at its original location.
  public func scoped(to project: String?) -> DictionaryStore {
    guard let name = Self.project(project) else {
      return projectName == nil ? self : DictionaryStore(fileURL: rootFile, fileManager: fileManager)
    }
    return DictionaryStore(root: self, projectName: name)
  }

  /// Keep dictionaries accessible even after the last meeting is moved or deleted.
  public func savedProjects() -> [String] {
    let folders = (try? fileManager.contentsOfDirectory(at: directory,
      includingPropertiesForKeys: nil, options: [.skipsHiddenFiles])) ?? []
    return folders.compactMap { folder -> String? in
      guard let name = Self.project(try? String(contentsOf: folder.appendingPathComponent("project.txt"),
                                                encoding: .utf8)),
            Self.folder(name) == folder.lastPathComponent,
            fileManager.fileExists(atPath: folder.appendingPathComponent(rootFile.lastPathComponent).path)
      else { return nil }
      return name
    }.sorted { $0.localizedStandardCompare($1) == .orderedAscending }
  }

  /// Runtime vocabulary. A project owns its spoken forms, including any shared alias.
  public func loadEntries(for project: String?) throws -> [DictionaryEntry] {
    try synchronized {
      let common = try scoped(to: nil).loadEntries()
      guard let name = Self.project(project) else { return common }
      return Self.combined(local: try scoped(to: name).loadEntries(), common: common)
    }
  }

  public static func combined(local: [DictionaryEntry], common: [DictionaryEntry]) -> [DictionaryEntry] {
    let keys = Set(local.flatMap(\.allSpokenForms).map { $0.lowercased() })
    guard !keys.isEmpty else { return common }
    return local + common.compactMap { item in
      guard !keys.contains(item.canonical.lowercased()) else { return nil }
      return DictionaryEntry(canonical: item.canonical,
        appellations: item.appellations.filter { !keys.contains($0.lowercased()) })
    }
  }

  public func hotwords(for project: String?) throws -> [String] {
    var seen = Set<String>()
    return try loadEntries(for: project).flatMap(\.allSpokenForms)
      .filter { seen.insert($0.lowercased()).inserted }
  }

  public struct MoveConflict: LocalizedError {
    public let word: String
    public var errorDescription: String? { "目标词典已有「\(word)」或相同别名。请先处理冲突，未移动任何词条。" }
  }

  /// Validate the entire selection first. Never remove a source word before the destination is durable.
  public func move(_ selection: [String], from source: String?, to destination: String?,
                   ifUnchanged snapshot: [String]) throws {
    guard Self.projectKey(source) != Self.projectKey(destination), !selection.isEmpty else { return }
    try synchronized {
      let origin = scoped(to: source)
      let target = scoped(to: destination)
      let selected = Set(selection)
      guard try origin.readWords() == snapshot, selected.isSubset(of: Set(snapshot)) else { throw Conflict() }
      let existing = try target.readWords()
      let exact = Set(existing)
      var used = Set(existing.compactMap(DictionaryEntry.parse).flatMap(\.allSpokenForms).map { $0.lowercased() })
      let additions = snapshot.filter { selected.contains($0) && !exact.contains($0) }
      for line in additions {
        guard let entry = DictionaryEntry.parse(line) else { throw MoveConflict(word: line) }
        for form in entry.allSpokenForms where !used.insert(form.lowercased()).inserted {
          throw MoveConflict(word: form)
        }
      }
      if !additions.isEmpty { try target.save(additions + existing, ifUnchanged: existing) }
      do {
        try origin.save(snapshot.filter { !selected.contains($0) }, ifUnchanged: snapshot)
      } catch {
        if !additions.isEmpty { try? target.save(existing, ifUnchanged: additions + existing) }
        throw error
      }
    }
  }
}
