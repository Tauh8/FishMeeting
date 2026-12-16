import Foundation
import FishMeetingCore

/// One background scan per refresh. Switching tabs just picks a prepared section.
struct DictionaryProjectIndex: Sendable {
  struct Section: Sendable {
    var words: [String] = []
    var harvest = HarvestBoxSections.empty
    var error: String?
  }

  var projects: [String] = []
  var sections: [String: Section] = [:]
  var totalPending: Int { sections.values.reduce(0) { $0 + $1.harvest.actionable.count } }

  subscript(project: String?) -> Section {
    sections[DictionaryStore.projectKey(project)] ?? Section()
  }

  static func read(store: DictionaryStore, meetings: MeetingStore, ignores: HarvestIgnoreStore,
                   known: [String]) -> Self {
    var index = Self()
    let records = meetings.listMeetings()
    var seen = Set<String>()
    for raw in known + records.compactMap({ $0.metadata.project }) + store.savedProjects() {
      guard let name = DictionaryStore.project(raw), seen.insert(DictionaryStore.projectKey(name)).inserted
      else { continue }
      index.projects.append(name)
    }
    var sources: [String: [HarvestSourceCandidate]] = [:]
    for record in records {
      guard !Task.isCancelled else { return Self() }
      guard let data = try? Data(contentsOf: record.paths.minutesStructured),
            let document = try? StructuredArtifactCodec.decode(MeetingMinutesDocument.self, from: data),
            let candidates = document.unknownProperNouns, !candidates.isEmpty else { continue }
      let ref = HarvestMeetingRef(directory: record.paths.directory, title: record.metadata.title,
                                 startedAt: record.metadata.startedAt)
      let key = DictionaryStore.projectKey(record.metadata.project)
      sources[key, default: []] += candidates.map {
        HarvestSourceCandidate(text: $0.text, variants: $0.variants ?? [], count: $0.count,
                               anchor: $0.anchor, meeting: ref)
      }
    }
    var common: [DictionaryEntry] = []
    for project in [nil] + index.projects.map(Optional.some) {
      guard !Task.isCancelled else { return Self() }
      let key = DictionaryStore.projectKey(project)
      var section = Section()
      do {
        section.words = try store.scoped(to: project).load()
        let own = DictionaryEntry.parseAll(section.words)
        let roster = DictionaryStore.combined(local: own, common: common)
        if project == nil { common = own }
        if let candidates = sources[key] {
          section.harvest = HarvestAggregator.aggregate(
            sources: candidates, rosterForms: roster.flatMap(\.allSpokenForms),
            ignored: try ignores.scoped(to: project).load())
        }
      } catch {
        section.error = "词典读取失败，请检查文件。\(error.localizedDescription)"
      }
      index.sections[key] = section
    }
    return index
  }
}
