import Foundation

extension MeetingMetadata {
  // IncrementalM4AWriter omits the leading silence when the microphone is first opened late.
  func recordingOffset(for source: AudioSource) -> TimeInterval {
    guard source == .me, let first = microphonePauseIntervals?.first,
      first.start == 0, let end = first.end, end.isFinite, end > 2 else { return 0 }
    return end
  }
}

extension MeetingPaths {
  package func recordingURL(for source: AudioSource) -> URL {
    source == .me ? microphoneAudio : systemAudio
  }

  // Keep the original live transcript intact. A new file job gets a separate, text-free
  // timing index. An interrupted publication cannot pair new timestamps with an older draft.
  func recordingTimingURL(for source: TranscriptSource?) -> URL? {
    guard source?.kind == TranscriptSource.cloudBatch,
      source?.model == ExternalRecordingImport.fileBinding.model,
      let jobs = source?.jobIDs, !jobs.isEmpty else { return nil }
    let hash = MinutesFingerprint.hex(of: Data(jobs.sorted().joined(separator: "\n").utf8))
    return directory.appendingPathComponent("transcript-timing-\(hash).json")
  }
}

struct RecordingTiming: Codable, Sendable {
  let source: AudioSource
  let start: TimeInterval
  let end: TimeInterval
}

/// The file and duration shown in the confirmation sheet. Never follow a replacement symlink
/// or implicitly include a newly added channel after the user has chosen what to send.
package struct MeetingRecordingTrack: Sendable, Equatable {
  package let source: AudioSource
  package let duration: TimeInterval
  private let size: Int
  private let modified: Date
  private let fileNumber: UInt64

  package var label: String { source == .me ? "麦克风" : "电脑声音" }
  package var supported: Bool { duration < 5 * 3600 }

  private static func attributes(_ url: URL) -> (Int, Date, UInt64)? {
    guard let attributes = try? FileManager.default.attributesOfItem(atPath: url.path),
      attributes[.type] as? FileAttributeType == .typeRegular,
      let size = attributes[.size] as? Int, size > 0,
      let modified = attributes[.modificationDate] as? Date,
      let number = attributes[.systemFileNumber] as? UInt64 else { return nil }
    return (size, modified, number)
  }

  package static func available(at paths: MeetingPaths) async -> [Self] {
    var tracks: [Self] = []
    for source in [AudioSource.others, .me] {
      let url = paths.recordingURL(for: source)
      guard !Task.isCancelled, let (size, modified, number) = attributes(url),
        let probe = await ExternalRecordingImport.probe(sourceFileURL: url) else { continue }
      tracks.append(Self(source: source, duration: probe.durationSeconds, size: size,
                         modified: modified, fileNumber: number))
    }
    return tracks
  }

  func matches(_ paths: MeetingPaths) -> Bool {
    guard let current = Self.attributes(paths.recordingURL(for: source)) else { return false }
    return current == (size, modified, fileNumber)
  }
}

/// Explicit, in-place file recognition. Neither stopping a meeting nor opening it submits audio.
package struct RecordingTranscription: Sendable {
  package let paths: MeetingPaths
  let meetingID: UUID
  let fingerprint: String?
  let tracks: [MeetingRecordingTrack]

  package init(paths: MeetingPaths, meetingID: UUID, fingerprint: String?, tracks: [MeetingRecordingTrack]) {
    self.paths = paths
    self.meetingID = meetingID
    self.fingerprint = fingerprint
    self.tracks = tracks
  }

  enum Failure: LocalizedError {
    case changed, invalidTrack, busy, missingKey
    var errorDescription: String? {
      switch self {
      case .changed: return "会议或录音已变化。请重新打开这场会议，再确认要转写的录音。"
      case .invalidTrack: return "请选择可读取且不足 5 小时的本地录音。"
      case .busy: return "这场会议已定稿或有其他任务在处理。"
      case .missingKey: return "未配置豆包语音 API Key。"
      }
    }
  }

  private func validate(_ store: MeetingStore) throws -> MeetingMetadata {
    try Task.checkCancellation()
    let snapshot = try store.readTranscriptSnapshot(at: paths)
    let metadata = snapshot.metadata
    guard metadata.id == meetingID, snapshot.transcriptFingerprint == fingerprint,
          tracks.allSatisfy({ $0.matches(paths) }) else { throw Failure.changed }
    guard !metadata.finalized, metadata.status != .recording, metadata.status != .processing,
      PostMeetingRecoveryBinding(metadata: metadata) == nil else { throw Failure.busy }
    return metadata
  }

  func run(store: MeetingStore,
           makeRecognizer: @Sendable () throws -> any RecordingFileRecognizing,
           progress: @escaping @MainActor @Sendable (String) -> Void) async throws {
    guard !tracks.isEmpty, Set(tracks.map(\.source)).count == tracks.count,
      tracks.allSatisfy(\.supported) else { throw Failure.invalidTrack }
    let lease = try store.acquireAudioReadLease(at: paths)
    defer { lease.release() }
    let initial = try validate(store)
    var segments: [NormalizedTranscriptSegment] = []
    var jobs: [String] = []
    for (index, track) in tracks.enumerated() {
      let recognizer = try makeRecognizer()
      guard let job = recognizer.jobID, !jobs.contains(job) else { throw Failure.invalidTrack }
      let prefix = "\(track.label) \(index + 1)/\(tracks.count)"
      await progress("\(prefix) · 正在准备录音")
      _ = try validate(store)
      let audio = try await PostMeetingAudioCompressor.makeUploadCopy(of: paths.recordingURL(for: track.source))
      defer { try? FileManager.default.removeItem(at: audio) }
      _ = try validate(store)
      let rows = try await recognizer.recognize(audio) { stage in
        switch stage {
        case .uploading: progress("\(prefix) · 正在上传")
        case .recognizing: progress("\(prefix) · 豆包正在识别")
        case .saving: progress("\(prefix) · 正在整理转写")
        case .streaming: break
        }
      }
      jobs.append(job)
      let offset = initial.recordingOffset(for: track.source)
      for row in rows where row.isFinal && row.t0.isFinite && row.t1.isFinite && row.t0 >= 0 && row.t1 >= row.t0 {
        let text = row.text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { continue }
        segments.append(.init(t0: row.t0 + offset, t1: row.t1 + offset, text: text,
                              source: track.source, speaker: track.source == .me ? "我" : row.speakerLabel))
      }
    }
    try Task.checkCancellation()
    let prepared = TranscriptPublisher.prepare(segments)
    guard !prepared.segments.isEmpty else { throw ExternalRecordingImport.ImportError.noSpeech }
    let binding = ExternalRecordingImport.fileBinding
    let source = TranscriptSource(kind: TranscriptSource.cloudBatch, provider: binding.providerID,
                                  model: binding.model, jobIDs: jobs)
    let timings = prepared.segments.map { RecordingTiming(source: $0.source, start: $0.t0, end: $0.t1) }
    let data = try JSONEncoder().encode(timings)
    guard let url = paths.recordingTimingURL(for: source) else { throw Failure.invalidTrack }
    try store.synchronized {
      let current = try validate(store)
      guard initial.transcriptSource == current.transcriptSource else { throw Failure.changed }
      try data.write(to: url, options: .withoutOverwriting)
      do {
        try store.publishTranscript(prepared.content, source: source, at: paths,
                                    recordingStats: prepared.channelStats)
      } catch {
        try? FileManager.default.removeItem(at: url)
        throw error
      }
      if let previous = paths.recordingTimingURL(for: current.transcriptSource), previous != url {
        try? FileManager.default.removeItem(at: previous)
      }
    }
    _ = CompletenessScanner().scan(paths: paths, meetingStore: store)
  }
}
