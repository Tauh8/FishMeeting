import Foundation

/// Only an explicit local file selection can enter this route. RecordingSession never calls it.
public enum ExternalRecordingImport {
  public static let speechBinding = RoleProviderBinding(
    role: .liveTranscriber, providerID: DoubaoRealtimeEngine.providerID, baseURL: "",
    model: DoubaoRealtimeEngine.model, automaticLanguageRouting: false)

  public enum Method: String, CaseIterable, Sendable {
    case file, streaming
    public static let preference = "companion.fileImport.method"
    public var label: String {
      self == .file ? "录音文件识别 2.0" : "流式语音识别 2.0"
    }
  }

  public enum Stage: Sendable, Equatable {
    case uploading, recognizing, streaming(Double), saving
  }

  public static let fileBinding = RoleProviderBinding(
    role: .batchASR, providerID: "volcengine-doubao-asr", baseURL: "",
    model: DoubaoFileRecognition.resource, asrResourceID: DoubaoFileRecognition.resource)

  /// Query a random task to check authorization, without uploading audio or creating a billed job.
  public static func checkFileAccess(apiKey: String) async throws {
    try await DoubaoFileRecognition(apiKey: apiKey).verify()
  }

  public struct ProbeResult: Equatable, Sendable {
    public let durationSeconds: TimeInterval
    public let fileSizeBytes: Int64
    public let audioFormat: String
  }

  public struct Request: Equatable, Sendable {
    public let sourceFileURL: URL
    public let title: String
    public let project: String
    public let startedAt: Date
    public let method: Method
    public let language: MeetingLanguage

    public init(sourceFileURL: URL, title: String, project: String = "",
                startedAt: Date, language: MeetingLanguage = .auto, method: Method = .file) {
      self.sourceFileURL = sourceFileURL
      self.title = title
      self.project = project
      self.startedAt = startedAt
      self.method = method
      self.language = language
    }
  }

  public enum ImportError: LocalizedError {
    case unreadable, noSpeech, incomplete
    public var errorDescription: String? {
      switch self {
      case .unreadable: return "无法读取音轨。请选择本机可播放的录音或带声音的视频。"
      case .noSpeech: return "没有识别到说话内容，请检查录音。原文件已保留。"
      case .incomplete: return "录音转写未完成，请检查网络后重试。原文件已保留。"
      }
    }
  }

  public static func probe(sourceFileURL url: URL) async -> ProbeResult? {
    guard url.isFileURL,
      let values = try? url.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey]),
      values.isRegularFile == true, let size = values.fileSize, size > 0,
      await PostMeetingAudioCompressor.hasReadableAudioTrack(at: url),
      let duration = await PostMeetingPipeline.probeAudioDuration(at: url),
      duration.isFinite, duration > 0
    else { return nil }
    return ProbeResult(durationSeconds: duration, fileSizeBytes: Int64(size),
                       audioFormat: url.pathExtension.uppercased())
  }

  typealias Progress = @MainActor @Sendable (Stage) -> Void

  static func importRecording(
    _ request: Request, providers: [RoleProviderBinding], meetingStore: MeetingStore,
    recognizer: any RecordingFileRecognizing, progress: @escaping Progress
  ) async throws -> MeetingRecord {
    guard let info = await probe(sourceFileURL: request.sourceFileURL) else {
      throw ImportError.unreadable
    }
    try Task.checkCancellation()
    if recognizer.jobID != nil && info.durationSeconds >= 5 * 3600 {
      throw DoubaoFileRecognition.Failure.invalidAudio
    }
    // Extract audio only. Keep a seekable mono M4A for replay, never copy video or rename a WAV.
    let fm = FileManager.default
    let audio = try await PostMeetingAudioCompressor.makeUploadCopy(of: request.sourceFileURL)
    defer { try? fm.removeItem(at: audio) }
    try Task.checkCancellation()
    let segments = try await recognizer.recognize(audio, progress: progress)
    guard !segments.isEmpty else { throw ImportError.noSpeech }
    let prepared = TranscriptPublisher.prepare(segments.map {
      NormalizedTranscriptSegment(t0: $0.t0, t1: $0.t1, text: $0.text, source: .others,
                                  speaker: $0.speakerLabel)
    })
    let title = request.title.trimmingCharacters(in: .whitespacesAndNewlines)
    let project = request.project.trimmingCharacters(in: .whitespacesAndNewlines)
    let fileTitle = request.sourceFileURL.deletingPathExtension().lastPathComponent
    var metadata = MeetingMetadata(
      title: title.isEmpty ? (fileTitle.isEmpty ? "会议" : fileTitle) : title, startedAt: request.startedAt,
      endedAt: request.startedAt.addingTimeInterval(info.durationSeconds),
      language: request.language, status: .completed, providers: providers,
      speakerChannelStats: prepared.channelStats, importedRecording: true,
      importedAudioFormat: "m4a", project: project.isEmpty ? nil : project)
    metadata.titleIsPlaceholder = title.isEmpty
    let content = Data(prepared.content.utf8)
    let binding = recognizer.jobID == nil ? speechBinding : fileBinding
    var source = TranscriptSource(kind: recognizer.jobID == nil ? TranscriptSource.liveTranscript : TranscriptSource.cloudBatch,
      provider: binding.providerID, model: binding.model, jobIDs: recognizer.jobID.map { [$0] })
    source.transcriptFingerprint = MinutesFingerprint.hex(of: content)
    metadata.transcriptSource = source

    // Reserve a new directory only at publication time. Never remove an existing meeting on error.
    try Task.checkCancellation()
    let directory = meetingStore.allocateMeetingDirectory(title: metadata.title, date: request.startedAt)
    try fm.createDirectory(at: directory, withIntermediateDirectories: false)
    let paths = MeetingPaths(directory: directory)
    do {
      try fm.moveItem(at: audio, to: paths.systemAudio)
      try fm.createDirectory(at: paths.summaryHistory, withIntermediateDirectories: true)
      try Data().write(to: paths.notes, options: .atomic)
      let writer = try LiveTranscriptWriter(fileURL: paths.liveTranscript)
      try await writer.writeImported(segments)
      try content.write(to: paths.transcript, options: .atomic)
      try Task.checkCancellation()
      try meetingStore.write(metadata, to: paths)
      return MeetingRecord(paths: paths, metadata: metadata)
    } catch {
      try? fm.removeItem(at: directory)
      throw error
    }
  }
}
