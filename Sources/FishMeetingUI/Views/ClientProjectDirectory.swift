import Combine
import Foundation
import FishMeetingCore

/// 会议、待办里出现的项目与显式创建的空项目共用一份候选列表。
@MainActor
final class ClientProjectDirectory: ObservableObject {
  private struct Entry: Equatable {
    var client: String
    var project: String
    var date: Date
    var key: String
  }
  private var meetings: [Entry] = []
  private var todos: [Entry] = []
  private var additions: [Entry] = []
  @Published private var entries: [Entry] = []

  private static let projectsKey = "FishMeeting.createdProjects"
  private let defaults: UserDefaults
  @Published private(set) var createdProjects: [String]

  init(defaults: UserDefaults = .standard) {
    self.defaults = defaults
    createdProjects = defaults.stringArray(forKey: Self.projectsKey) ?? []
  }

  func refreshCreatedProjects() {
    let current = defaults.stringArray(forKey: Self.projectsKey) ?? []
    if createdProjects != current { createdProjects = current }
  }

  func createProject(_ value: String) {
    refreshCreatedProjects()
    let name = clean(value)
    guard !name.isEmpty, name != "未标注",
      !createdProjects.contains(where: { $0.caseInsensitiveCompare(name) == .orderedSame })
    else { return }
    createdProjects.insert(name, at: 0)
    defaults.set(createdProjects, forKey: Self.projectsKey)
  }

  func forgetEmptyProject(_ name: String) {
    refreshCreatedProjects()
    guard !meetings.contains(where: { $0.project == name }) else { return }
    createdProjects.removeAll { $0 == name }
    defaults.set(createdProjects, forKey: Self.projectsKey)
  }

  var clients: [String] { unique(entries.map(\.client)) }

  func projects(for client: String) -> [String] {
    let client = clean(client)
    let recorded = entries.filter { client.isEmpty || $0.client == client }.map(\.project)
    return unique(recorded + createdProjects)
  }

  func client(for project: String) -> String? {
    let project = clean(project)
    guard !project.isEmpty else { return nil }
    return entries.first { $0.project == project && !$0.client.isEmpty }?.client
  }

  func replaceMeetings(_ items: [MeetingLibraryItem]) {
    meetings = items.map {
      Entry(
        client: clean($0.client ?? ""), project: clean($0.project ?? ""), date: $0.startedAt,
        key: $0.id)
    }
    rebuild()
  }

  func replaceTodos(_ items: [TodoItem]) {
    todos = items.filter { $0.removedAt == nil }.map {
      Entry(
        client: clean($0.client ?? ""), project: clean($0.project ?? ""), date: $0.updatedAt,
        key: $0.id.uuidString)
    }
    rebuild()
  }

  func remember(client: String, project: String, at date: Date = .now) {
    let client = clean(client)
    let project = clean(project)
    guard !client.isEmpty || !project.isEmpty else { return }
    additions.removeAll { $0.client == client && $0.project == project }
    additions.append(
      Entry(client: client, project: project, date: date, key: "\(client)\u{0}\(project)"))
    rebuild()
  }

  func selectingClient(_ client: String, project: String) -> (client: String, project: String) {
    let client = clean(client)
    let project = clean(project)
    return (client, client.isEmpty || projects(for: client).contains(project) ? project : "")
  }

  func selectingProject(_ project: String, client: String) -> (client: String, project: String) {
    let project = clean(project)
    let client = clean(client)
    return (client, project)
  }

  private func rebuild() {
    let next = (meetings + todos + additions).sorted {
      $0.date == $1.date ? $0.key < $1.key : $0.date > $1.date
    }
    if next != entries { entries = next }
  }

  private func clean(_ value: String) -> String {
    value.trimmingCharacters(in: .whitespacesAndNewlines)
  }
  private func unique(_ values: [String]) -> [String] {
    var seen: Set<String> = []
    return values.filter { !$0.isEmpty && seen.insert($0).inserted }
  }
}
