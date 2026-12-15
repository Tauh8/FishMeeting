import AVFAudio
import FishMeetingCore
import SwiftUI

struct RecordingInteraction {
  let index: RecordingPlaybackIndex
  let playing: Int?
  let toggle: (Int, RecordingPlaybackIndex.Clip) -> Void
}

extension EnvironmentValues {
  @Entry var recordingInteraction: RecordingInteraction? = nil
}

/// Scoped to the detail view. The audio render thread stops at the scheduled sample,
/// even if the UI is busy scrolling a long transcript.
@MainActor
final class RecordedPhrasePlayer: ObservableObject {
  @Published private(set) var playing: Int?
  @Published private(set) var index: RecordingPlaybackIndex?
  @Published var error: String?
  private var identity: String?
  private var engine: AVAudioEngine?
  private var generation = UUID()
  private var task: Task<Void, Never>?

  func prepare(id: String, paths: MeetingPaths, snapshot: MeetingTranscriptSnapshot) async {
    reset()
    let result = await Task.detached(priority: .userInitiated) {
      RecordingPlaybackIndex(paths: paths, snapshot: snapshot)
    }.value
    guard !Task.isCancelled else { return }
    identity = id
    index = result
  }

  func interaction(id: String, paths: MeetingPaths) -> RecordingInteraction? {
    guard identity == id, let index else { return nil }
    return RecordingInteraction(index: index, playing: playing) { [weak self] line, clip in
      guard let self, self.identity == id else { return }
      self.toggle(line: line, clip: clip, at: paths)
    }
  }

  func reset() {
    stop()
    index = nil
    identity = nil
    error = nil
  }

  func stop() {
    generation = UUID()
    task?.cancel()
    task = nil
    engine?.stop()
    engine = nil
    playing = nil
  }

  private func toggle(line: Int, clip: RecordingPlaybackIndex.Clip, at paths: MeetingPaths) {
    let wasPlaying = playing == line
    stop()
    error = nil
    guard !wasPlaying else { return }
    let ticket = generation
    playing = line
    let url = paths.recordingURL(for: clip.source)
    task = Task { [weak self] in
      do {
        let file = try await Task.detached(priority: .userInitiated) {
          try AVAudioFile(forReading: url)
        }.value
        guard let self, !Task.isCancelled, self.generation == ticket else { return }
        let rate = file.processingFormat.sampleRate
        let start = max(0, (clip.start - 0.06) * rate).rounded(.down)
        let end = min(Double(file.length), ((clip.end + 0.08) * rate).rounded(.up))
        guard end > start, let first = AVAudioFramePosition(exactly: start),
          let count = AVAudioFrameCount(exactly: end - start) else { throw CocoaError(.fileReadCorruptFile) }
        let engine = AVAudioEngine()
        let node = AVAudioPlayerNode()
        engine.attach(node)
        engine.connect(node, to: engine.mainMixerNode, format: file.processingFormat)
        try engine.start()
        self.engine = engine
        node.scheduleSegment(file, startingFrame: first, frameCount: count, at: nil,
                             completionCallbackType: .dataPlayedBack) { [weak self] _ in
          Task { @MainActor in
            guard let self, self.generation == ticket else { return }
            self.stop()
          }
        }
        node.play()
      } catch {
        guard let self, self.generation == ticket, !Task.isCancelled else { return }
        self.stop()
        let track = clip.source == .me ? "麦克风" : "电脑声音"
        self.error = "无法回听这句\(track)录音，请检查原录音是否完整及声音输出设备。"
      }
    }
  }
}
