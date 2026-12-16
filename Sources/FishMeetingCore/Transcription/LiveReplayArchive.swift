import Foundation
import Synchronization

/// A sparse, unlinked PCM file per source. No heap growth with recording duration,
/// no recoverable cache pathname even if the app is force-quit mid-meeting.
final class LiveReplayArchive: Sendable {
  private struct Storage {
    var files: [AudioSource: FileHandle] = [:]
  }
  private let storage = Mutex(Storage())

  let rate: DoubaoLiveOptions.Rate

  private let speakers: LiveSpeakerResolver

  init(rate: DoubaoLiveOptions.Rate = .hz16000, speakers: LiveSpeakerResolver = LiveSpeakerResolver()) {
    self.rate = rate
    self.speakers = speakers
  }

  func resolveSpeaker(_ id: String, from start: Double, to end: Double,
                      channel: inout LiveSpeakerResolver.Channel) -> String? {
    // Read at most five seconds. Inference never holds the archive lock or runs on capture.
    let bytes = rate.rawValue * 2
    let pcm: Data = storage.withLock { state in
      guard start >= 0, end < 864000, end - start >= 1.5, let file = state.files[.others] else { return Data() }
      let duration = min(end - start, 5)
      let offset = start + (end - start - duration) / 2
      do {
        try file.seek(toOffset: UInt64((offset * Double(rate.rawValue)).rounded()) * 2)
        return try file.read(upToCount: Int(duration * Double(bytes)) & ~1) ?? Data()
      } catch { return Data() }
    }
    return speakers.resolve(id, pcm: pcm, rate: rate.rawValue, channel: &channel)
  }

  func append(_ pcm: Data, source: AudioSource, at time: Double) {
    guard time.isFinite, time >= 0, time < 864000 else { return }
    try? storage.withLock { state in
      if state.files[source] == nil {
        let fm = FileManager.default
        let url = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try Data().write(to: url, options: .withoutOverwriting)
        defer { try? fm.removeItem(at: url) }
        state.files[source] = try FileHandle(forUpdating: url)
      }
      guard let file = state.files[source] else { return }
      try file.seek(toOffset: UInt64((time * Double(rate.rawValue)).rounded()) * 2)
      try file.write(contentsOf: pcm)
    }
  }

  func wave(for row: TranscriptSegment) throws -> Data {
    guard row.t0 >= 0, row.t1 > row.t0, row.t1 < 864000 else { throw CocoaError(.fileReadCorruptFile) }
    let pcm = try storage.withLock { state -> Data in
      guard let file = state.files[row.source] else { throw CocoaError(.fileNoSuchFile) }
      try file.seek(toOffset: UInt64(max(0, row.t0 - 0.07) * Double(rate.rawValue)) * 2)
      guard let data = try file.read(upToCount: Int(min(120, row.t1 - row.t0 + 0.16) * Double(rate.rawValue)) * 2),
        !data.isEmpty else { throw CocoaError(.fileReadCorruptFile) }
      return data
    }
    var wav = Data("RIFF".utf8)
    func put<T: FixedWidthInteger>(_ n: T) {
      withUnsafeBytes(of: n.littleEndian) { wav.append(contentsOf: $0) }
    }
    put(UInt32(pcm.count + 36))
    wav.append(Data("WAVEfmt ".utf8))
    put(UInt32(16)); put(UInt16(1)); put(UInt16(1)); put(UInt32(rate.rawValue)); put(UInt32(rate.rawValue * 2))
    put(UInt16(2)); put(UInt16(16))
    wav.append(Data("data".utf8))
    put(UInt32(pcm.count))
    wav.append(pcm)
    return wav
  }
}

package enum LiveSpeakerNames {
  package static func url(in directory: URL) -> URL {
    directory.appendingPathComponent("live-speaker-names.json")
  }

  package static func read(in directory: URL) -> [String: String] {
    (try? JSONDecoder().decode([String: String].self, from: Data(contentsOf: url(in: directory)))) ?? [:]
  }
}
