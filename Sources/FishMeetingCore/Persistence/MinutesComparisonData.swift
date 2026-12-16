import Foundation

/// A sidecar can describe the current or an archived transcript. Only display
/// historical quotes after verifying the snapshot bytes against their receipt.
package struct MinutesComparisonData: Sendable {
  package var document: MeetingMinutesDocument?
  package var original: MeetingTranscriptSnapshot?
  package var currentSource = false
  package init() {}

  package static func load(_ revision: MinutesHistoryRevision?, paths: MeetingPaths) -> Self {
    var result = Self()
    let files = TranscriptHistoryWriter(paths: paths, fileManager: .default)
    guard let current = try? MeetingStore(rootDirectory: paths.directory.deletingLastPathComponent())
      .readTranscriptSnapshot(at: paths) else { return result }
    var artifact: String?
    var expected: String?
    if let revision {
      guard (revision.id as NSString).lastPathComponent == revision.id,
            revision.id.hasSuffix(".md"), (try? files.requireDirectory(paths.minutesHistory)) != nil
      else { return result }
      let url = paths.minutesHistory.appendingPathComponent(revision.id).deletingPathExtension().appendingPathExtension("json")
      guard let bytes = try? files.readRegularIfPresent(url),
            let sidecar = try? StructuredArtifactCodec.decode(MinutesHistorySidecar.self, from: bytes)
      else { return result }
      result.document = sidecar.document
      expected = sidecar.transcriptFingerprint
      artifact = MinutesFingerprint.hex(of: Data(revision.content.utf8))
    } else if let data = try? files.readRegularIfPresent(paths.minutesStructured) {
      result.document = try? StructuredArtifactCodec.decode(MeetingMinutesDocument.self, from: data)
      artifact = MinutesFingerprint.hex(of: data)
    }
    func fingerprint(_ metadata: MeetingMetadata) -> String? {
      metadata.minutesInputFingerprints?.values.first { $0.artifact == artifact }?.transcript
    }
    expected = expected ?? fingerprint(current.metadata)
    if let expected, expected == current.transcriptFingerprint {
      result.currentSource = true
      result.original = current
      return result
    }
    guard (try? files.requireDirectory(paths.transcriptHistory)) != nil,
          let folders = try? FileManager.default.contentsOfDirectory(at: paths.transcriptHistory, includingPropertiesForKeys: nil)
    else { return result }
    struct Receipt: Decodable { var transcriptFingerprint: String? }
    let decoder = JSONDecoder()
    decoder.dateDecodingStrategy = .iso8601
    for folder in folders where UUID(uuidString: folder.lastPathComponent) != nil {
      guard (try? files.requireDirectory(folder)) != nil,
            let receipt = try? files.readRegularIfPresent(folder.appending(path: "receipt.json")),
            let hash = try? JSONDecoder().decode(Receipt.self, from: receipt).transcriptFingerprint,
            let data = try? files.readRegularIfPresent(folder.appending(path: "meeting.json")),
            var metadata = try? decoder.decode(MeetingMetadata.self, from: data),
            metadata.id == current.metadata.id, hash == (expected ?? fingerprint(metadata)),
            let transcript = try? files.readRegularIfPresent(folder.appending(path: "transcript.md")),
            MinutesFingerprint.hex(of: transcript) == hash else { continue }
      metadata.excludedRanges = (metadata.excludedRanges ?? []) + (current.metadata.excludedRanges ?? [])
      metadata.excludedSpeakers = (metadata.excludedSpeakers ?? []) + (current.metadata.excludedSpeakers ?? [])
      result.original = MeetingTranscriptSnapshot(metadata: metadata,
        transcript: String(data: transcript, encoding: .utf8), transcriptFingerprint: hash)
      return result
    }
    return result
  }
}

package struct MinutesChange: Equatable, Sendable {
  package var old: AnchoredText?
  package var new: AnchoredText?
  package static func compare(_ before: [AnchoredText], _ after: [AnchoredText]) -> [Self] {
    var remaining = before
    var inserted: [AnchoredText] = []
    var changes: [Self] = []
    for point in after {
      if let match = remaining.firstIndex(where: { $0.text == point.text }) {
        let old = remaining.remove(at: match)
        if old.anchor != point.anchor { changes.append(.init(old: old, new: point)) }
      } else { inserted.append(point) }
    }
    func terms(_ text: String) -> Set<String> {
      let chars = text.lowercased().filter { $0.isLetter || $0.isNumber }
      return Set(zip(chars, chars.dropFirst()).map { String([$0, $1]) })
    }
    for point in inserted {
      let words = terms(point.text)
      let scores = remaining.map { candidate -> Double in
        let prior = terms(candidate.text)
        let overlap = Double(words.intersection(prior).count) / Double(max(1, min(words.count, prior.count)))
        return overlap + (point.anchor != nil && candidate.anchor == point.anchor ? 0.45 : 0)
      }
      if let index = scores.indices.max(by: { scores[$0] < scores[$1] }), scores[index] >= 0.45 {
        changes.append(.init(old: remaining.remove(at: index), new: point))
      } else { changes.append(.init(old: nil, new: point)) }
    }
    return changes + remaining.map { .init(old: $0, new: nil) }
  }
}
