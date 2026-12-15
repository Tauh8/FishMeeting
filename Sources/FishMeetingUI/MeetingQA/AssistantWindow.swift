import AppKit
import FishMeetingCore
import SwiftUI

extension Notification.Name {
  static let assistantNoteAdded = Notification.Name("fishmeeting.assistantNoteAdded")
}

extension EnvironmentValues {
  @Entry var assistantArchive: URL? = nil
}

@MainActor
final class AssistantWindow: NSObject, NSWindowDelegate {
  static let shared = AssistantWindow()
  private var panel: NSPanel?
  private var live = false
  private var load: Task<Void, Never>?
  private let player = RecordedPhrasePlayer()
  private var lines: [TranscriptSpeechLine] = []
  private var archive: URL?

  func closeLive() { if live { close() } }
  func close() {
    load?.cancel()
    player.reset()
    lines = []
    archive = nil
    panel?.orderOut(nil)
    panel?.contentView = nil
    panel = nil
  }
  func windowWillClose(_ notification: Notification) { close() }

  func openArchive(_ directory: URL, focus: Double? = nil) {
    guard MeetingQASettings.isEnabled(), let settings = AssistantRuntime.shared.settings else { return }
    close()
    live = false
    archive = directory
    let paths = MeetingPaths(directory: directory)
    load = Task {
      let data = await Task.detached {
        try? MeetingStore().readTranscriptSnapshot(at: paths)
      }.value
      guard !Task.isCancelled, let data else { return }
      let metadata = data.metadata
      let policy = ExclusionPolicy(metadata: metadata)
      lines = TranscriptSpeakerNaming.rows(in: data.transcript ?? "", names: metadata.speakerNames ?? [:],
        overrides: metadata.speakerOverrides ?? [:]).compactMap {
          guard case .speech(let line) = $0, !policy.isExcluded(speakerLabel: line.originalSpeaker),
            !policy.isExcluded(speakerLabel: line.speaker), let start = TranscriptAnchor(timecode: line.timestamp).seconds,
            !policy.isExcluded(time: start) else { return nil }
          return line
        }
      let segments = lines.compactMap { line -> TranscriptSegment? in
        guard let time = TranscriptAnchor(timecode: line.timestamp).seconds else { return nil }
        return TranscriptSegment(t0: time, t1: time, text: line.text, isFinal: true,
          source: line.isMe ? .me : .others, speaker: line.speaker)
      }
      let snapshot = MeetingQASnapshot(segments: segments, topics: [], meetingDirectory: directory,
        meetingElapsed: segments.last?.t1)
      let host = MeetingQAHost(settings: settings, meetingDirectory: directory,
        meetingElapsed: { snapshot.meetingElapsed }, onOpenMeeting: { url in
          AssistantRuntime.shared.coordinator?.openLibrary(focus: url)
        })
      let controller = MeetingQAControllerRegistry.shared.controller(for: directory)
      if let focus {
        controller.followUpHint = nil
        controller.focusTime = focus
        controller.draft = "这句话是什么意思？结合前后文解释。"
      }
      present(controller, host: host, title: metadata.title, snapshot: { snapshot }) { time in
        AssistantRuntime.shared.coordinator?.openLibrary(focus: directory, transcriptSeconds: time)
      }
      await player.prepare(id: directory.path, paths: paths, snapshot: data)
    }
  }

  func replay(_ time: Double, in directory: URL?) -> Bool {
    guard let directory else { return false }
    if directory == archive, let interaction = player.interaction(id: directory.path, paths: MeetingPaths(directory: directory)),
      let line = lines.first(where: { TranscriptAnchor(timecode: $0.timestamp).seconds == time }),
      let clip = interaction.index.clips[line.index] {
      interaction.toggle(line.index, clip)
      return true
    }
    guard let session = AssistantRuntime.shared.session, session.currentMeetingDirectory == directory,
      session.supportsLiveReplay, let row = session.liveSegments.first(where: { $0.isFinal && Int($0.t0) == Int(time) })
      else { return false }
    session.replayPhrase(row)
    return true
  }

  func openLive(_ controller: MeetingQAController, host: MeetingQAHost, jump: @escaping (Double) -> Void) {
    close()
    live = true
    present(controller, host: host, title: "正在记录", snapshot: {
      let session = AssistantRuntime.shared.session
      let same = session?.currentMeetingDirectory == host.meetingDirectory
      return MeetingQASnapshot(segments: same ? session?.liveSegments ?? [] : [], topics: [],
        meetingDirectory: host.meetingDirectory, meetingElapsed: host.meetingElapsed())
    }, jump: jump)
  }

  private func present(_ controller: MeetingQAController, host: MeetingQAHost, title: String,
                       snapshot: @escaping () -> MeetingQASnapshot, jump: @escaping (Double) -> Void) {
    let panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 484, height: 660),
      styleMask: [.titled, .resizable, .closable, .utilityWindow], backing: .buffered, defer: false)
    panel.isReleasedWhenClosed = false
    panel.hidesOnDeactivate = false
    panel.level = .floating
    panel.title = "会议助手 · \(title)"
    panel.contentMinSize = NSSize(width: 360, height: 460)
    panel.contentView = NSHostingView(rootView: VStack(spacing: 0) {
      HStack {
        Label("会议助手", systemImage: "sparkles").font(.headline)
        Spacer()
        Button("新问题") { controller.reset(snapshot: snapshot()) }.buttonStyle(.plain)
      }.padding(14)
      Divider()
      MeetingQAPaneView(controller: controller, snapshot: snapshot, host: host, onJumpToTranscript: jump)
    }.background(Tokens.V1.Color.paper))
    self.panel = panel
    panel.delegate = self
    panel.center()
    panel.makeKeyAndOrderFront(nil)
    controller.requestFocus()
  }
}
