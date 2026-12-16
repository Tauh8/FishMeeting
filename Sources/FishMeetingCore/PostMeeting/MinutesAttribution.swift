import Foundation

/// Model pronouns describe whoever spoke. A remote speaker saying "I" is
/// insufficient evidence to put an item in the local user's task list.
struct MinutesAttribution {
  let speakers: Set<String>
  let localTimes: Set<String>
  let transcript: String
  let knownNames: Set<String>

  init(_ extraction: MinutesExtractionContext) {
    transcript = extraction.harvestTranscript
    knownNames = Set(extraction.rosterForms)
    var names = Set<String>()
    var local = Set<String>()
    for row in TranscriptSpeakerNaming.rows(in: transcript) {
      guard case .speech(let line) = row else { continue }
      names.insert(line.speaker)
      if line.isMe { local.insert(line.timestamp) }
    }
    speakers = names
    localTimes = local
  }

  func resolve(_ action: SummaryActionItem) -> SummaryActionItem {
    guard !speakers.isEmpty else { return action }
    var owner = action.owner
    if let label = owner, label.hasPrefix("发言人") || label.hasPrefix("说话人") {
      let suffix = label.dropFirst(3).trimmingCharacters(in: .whitespacesAndNewlines)
      if !suffix.isEmpty, suffix.allSatisfy(\.isNumber) {
        owner = [label, "说话人 " + suffix, "发言人 " + suffix, "说话人" + suffix, "发言人" + suffix]
          .first(where: speakers.contains)
      }
    }
    if let name = owner, !speakers.contains(name), !knownNames.contains(name), !transcript.contains(name) {
      owner = nil
    }
    let local = action.recordedAt.map { localTimes.contains($0.timecode) } == true
    var ownership = action.ownership
    if owner == TranscriptSpeakerNaming.selfSpeakerLabel {
      if !local { owner = nil; ownership = .unknown }
    } else if ownership == .me {
      if owner != nil { ownership = .other }
      else if !local { ownership = .unknown }
    }
    if owner == nil && ownership == .other { ownership = .unknown }
    return SummaryActionItem(id: action.id, text: action.text, owner: owner, deadline: action.deadline,
      topicTitle: action.topicTitle, kind: action.kind, ownership: ownership,
      recordedAt: action.recordedAt, updates: action.updates, evidence: action.evidence, origin: action.origin)
  }
}
