import Foundation

/// Indexed by the unfiltered transcript line number. Searching, renaming, or hiding a speaker
/// must never change the selected audio track or which utterance ends the clip.
package struct RecordingPlaybackIndex: Sendable {
  package struct Clip: Sendable {
    package let source: AudioSource
    package let start: TimeInterval
    package let end: TimeInterval
    package let approximate: Bool
    let words: [TranscriptWord]

    // A single ASR turn may contain several written sentences. Prefer actual word boundaries
    // where text aligns, falling back to an estimate for old files without word timings.
    package func sentence(in text: String, atUTF16 index: Int) -> Clip? {
      let string = text as NSString
      guard index >= 0, index < string.length else { return nil }
      var ends = [0]
      for match in text.matches(of: /[。！？!?]+[”」』"’]*|\.(?=\s|$)/) {
        ends.append(NSMaxRange(NSRange(match.range, in: text)))
      }
      if ends.last != string.length { ends.append(string.length) }
      guard ends.count > 2, let i = ends.firstIndex(where: { $0 > index }) else { return nil }
      let range = NSRange(location: ends[i - 1], length: ends[i] - ends[i - 1])
      let prefix = string.substring(to: range.location)
      let sentence = string.substring(with: range)
      func count(_ value: String) -> Int { value.filter { $0.isLetter || $0.isNumber }.count }
      let left = count(prefix)
      let right = left + count(sentence)
      guard right > left else { return nil }
      let total = count(text)
      if !words.isEmpty, words.map(\.text).joined().filter({ $0.isLetter || $0.isNumber })
          == text.filter({ $0.isLetter || $0.isNumber }) {
        var cursor = 0
        let matching = words.filter { word in
          let from = cursor
          cursor += count(word.text)
          return cursor > left && from < right && cursor > from
        }
        if let first = matching.first, let last = matching.last,
          first.t0 >= start, last.t1 <= end, last.t1 > first.t0 {
          return Clip(source: source, start: first.t0, end: last.t1, approximate: false, words: [])
        }
      }
      let unit = (end - start) / Double(total)
      return Clip(source: source, start: start + unit * Double(left), end: start + unit * Double(right),
                  approximate: true, words: [])
    }
  }

  package let clips: [Int: Clip]
  package let hasEstimates: Bool

  private struct Key: Hashable {
    let timestamp: String
    let speaker: String
  }

  package init(paths: MeetingPaths, snapshot: MeetingTranscriptSnapshot) {
    let metadata = snapshot.metadata
    let lines = TranscriptSpeakerNaming.rows(in: snapshot.transcript ?? "").compactMap { row -> TranscriptSpeechLine? in
      if case .speech(let line) = row { return line }
      return nil
    }
    var clips: [Int: Clip] = [:]
    var live: [Key: [TranscriptSegment]] = [:]
    if snapshot.verifiedSource == .cloudBatch,
      let url = paths.recordingTimingURL(for: metadata.transcriptSource),
      let data = try? Data(contentsOf: url),
      let timings = try? JSONDecoder().decode([RecordingTiming].self, from: data),
      timings.count == lines.count {
      for (line, timing) in zip(lines, timings) where timing.start >= 0 && timing.end > timing.start {
        let offset = metadata.recordingOffset(for: timing.source)
        clips[line.index] = Clip(source: timing.source, start: max(0, timing.start - offset),
                                 end: timing.end - offset, approximate: false, words: [])
      }
    } else if snapshot.verifiedSource != .cloudBatch || metadata.importedRecording == true {
      for row in (try? LiveTranscriptWriter.read(from: paths.liveTranscript)) ?? []
        where row.t0 >= 0 && row.t1 > row.t0 {
        let key = Key(timestamp: TranscriptPublisher.elapsedLabel(row.t0), speaker: row.speakerLabel)
        live[key, default: []].append(row)
      }
    }
    for line in lines where clips[line.index] == nil {
      let key = Key(timestamp: line.timestamp, speaker: line.originalSpeaker)
      guard var matches = live[key], !matches.isEmpty else { continue }
      let index = matches.firstIndex { $0.text == line.text } ?? 0
      let row = matches.remove(at: index)
      live[key] = matches
      let offset = metadata.recordingOffset(for: row.source)
      let words = (row.words ?? []).map {
        TranscriptWord(text: $0.text, t0: $0.t0 - offset, t1: $0.t1 - offset)
      }
      clips[line.index] = Clip(source: row.source, start: max(0, row.t0 - offset), end: row.t1 - offset,
                               approximate: false, words: words)
    }

    // Some older meetings have only transcript.md. Avoid playing minutes of silence for the
    // last line or a long pause. A simultaneous voice with the same timestamp cannot be an end marker.
    var nextTime: TimeInterval?
    var laterTime: TimeInterval?
    for line in lines.reversed() {
      guard let time = TranscriptAnchor(timecode: line.timestamp).seconds else { continue }
      if time != nextTime {
        laterTime = nextTime
        nextTime = time
      }
      guard clips[line.index] == nil else { continue }
      let stats = metadata.speakerChannelStats?[line.originalSpeaker]
      let mic = line.originalSpeaker == "我" || ((stats?.microphoneDurationSeconds ?? 0) > 0
        && stats?.systemAudioDurationSeconds == 0)
      let source: AudioSource = mic && metadata.importedRecording != true ? .me : .others
      let start = max(0, time - metadata.recordingOffset(for: source))
      let limit = start + max(3, Double(line.text.count) * 0.55 + 1.5)
      let end = laterTime.map { $0 > time ? min(limit, start + ($0 - time) + 0.35) : limit } ?? limit
      clips[line.index] = Clip(source: source, start: start, end: end, approximate: true, words: [])
    }
    self.clips = clips
    self.hasEstimates = clips.values.contains(where: \.approximate)
  }
}
