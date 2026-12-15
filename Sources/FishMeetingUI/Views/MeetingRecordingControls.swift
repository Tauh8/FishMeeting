import FishMeetingCore
import SwiftUI

extension MeetingLibraryModel {
  func recordingStage(for item: MeetingLibraryItem) -> PostMeetingStage? {
    postMeetingTasks.stage(for: item.paths.directory, kinds: [.recordingTranscription])
  }

  func recordingBlock(for item: MeetingLibraryItem) -> String? {
    if item.status == .recording { return "会议结束后即可用录音转写。" }
    if !item.hasAudio { return "本场没有保留原录音，无法回听或用录音转写。" }
    if item.finalized { return "会议已定稿，无法替换转写。" }
    if item.pendingRecovery != nil { return "本场有待处理的转写任务，请先核对原任务。" }
    if item.status == .processing || postMeetingTasks.isRunning(directory: item.paths.directory)
      || isCleaningRemoteAudio(for: item) { return "请等本场当前任务结束。" }
    if hasFailedArtifacts(for: item) { return "请重新扫描会议库后再试。" }
    if isReloading || !hasLoadedArtifacts(for: item) { return "正在读取会议…" }
    return nil
  }

  func submitRecording(_ item: MeetingLibraryItem, tracks: [MeetingRecordingTrack]) -> Bool {
    guard let current = selectedItem, current.meetingID == item.meetingID,
      current.id == item.id, current.transcriptFingerprint == item.transcriptFingerprint,
      recordingBlock(for: current) == nil, !tracks.isEmpty else { return false }
    let request = RecordingTranscription(paths: item.paths, meetingID: item.meetingID,
                                         fingerprint: item.transcriptFingerprint, tracks: tracks)
    return postMeetingTasks.startRecordingTranscription(request)
  }
}

extension MeetingLibraryView {
  @ViewBuilder
  func recordingStatus(_ item: MeetingLibraryItem) -> some View {
    if case .failed(let reason) = model.recordingStage(for: item) {
      NoticeShell(level: .hint, systemImage: "exclamationmark.circle",
        text: "录音转写未完成，原内容已保留。\(reason)") {
          if model.postMeetingTasks.transcriptionFailureCause(for: item.paths.directory) == .transcriptionCredentials {
            MeetingSettingsLink("配置录音导入", pane: .files)
          }
        }
    } else if case .finished(let notice) = model.recordingStage(for: item) {
      NoticeShell(level: .hint, systemImage: "checkmark.circle",
        text: item.hasFormalMinutes ? "\(notice)。如需更新纪要，请重新生成。" : notice) { EmptyView() }
    } else if let advice = model.postMeetingFailureAdvice(for: item) {
      postMeetingFailureNotice(item, advice: advice)
    }
  }

  func recordingButton(_ item: MeetingLibraryItem) -> some View {
    let block = model.recordingBlock(for: item)
    return Button {
      phrasePlayer.stop()
      recordingToTranscribe = item
    } label: {
      Label(item.hasAuthoritativeTranscript ? "重新转写" : "用录音转写",
            systemImage: item.hasAuthoritativeTranscript ? "arrow.clockwise" : "waveform")
        .lineLimit(1)
    }
    .buttonStyle(item.hasAuthoritativeTranscript ? V1ButtonStyle.v1Outline : V1ButtonStyle.v1Primary)
    .disabled(block != nil)
    .help(block ?? "选择本场录音，使用豆包录音文件识别 2.0 转写。提交前可确认音轨和时长。")
    .runtimeAccessibilityIdentifier("transcript.recording.open")
  }

  func emptyRecordingTranscript(_ item: MeetingLibraryItem) -> some View {
    let working = model.postMeetingStage(for: item).isRunning
    let blocked = model.recordingBlock(for: item)
    return VStack(spacing: 14) {
      Image(systemName: item.hasAudio ? "waveform" : "waveform.slash")
        .font(.system(size: 26, weight: .medium))
        .foregroundStyle(Tokens.V1.Color.accent)
        .frame(width: 64, height: 64)
        .background(Tokens.Color.acSoft, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
      Text(working ? "正在转写录音" : "这场会议还没有转写")
        .font(.system(size: 18, weight: .semibold))
      Text(working ? "可以离开此页，完成后转写会保存在本场会议中。"
        : blocked ?? "使用豆包录音文件识别 2.0 转写已保存的录音，无需重新导入。")
        .foregroundStyle(Tokens.V1.Color.ink3)
        .multilineTextAlignment(.center)
        .fixedSize(horizontal: false, vertical: true)
      if !working, item.hasAudio, !item.finalized {
        recordingButton(item)
      }
    }
    .padding(28)
    .frame(maxWidth: .infinity, maxHeight: .infinity)
  }

  @ViewBuilder
  func recordingToolbar(_ item: MeetingLibraryItem) -> some View {
    if let line = phrasePlayer.playing {
      Button { phrasePlayer.stop() } label: {
        Label("停止回听", systemImage: "stop.circle.fill")
      }
      .buttonStyle(.v1Quiet)
      .help("停止回听第 \(line + 1) 段")
    } else if !item.hasAudio {
      Text("原录音不可用").font(Tokens.V1.Text.meta.font).foregroundStyle(Tokens.V1.Color.ink3)
    } else if phrasePlayer.index?.hasEstimates == true {
      ViewThatFits(in: .horizontal) {
        Label("按时间戳估算回听范围", systemImage: "clock")
        Image(systemName: "clock")
      }
      .font(Tokens.V1.Text.meta.font)
      .foregroundStyle(Tokens.V1.Color.ink3)
      .help("部分发言缺少精确起止时间，回听可能包含相邻语音。重新转写后可使用新的分句时间。")
    }
    if item.hasAudio, !item.finalized, model.recordingStage(for: item)?.isRunning != true {
      recordingButton(item)
    }
  }
}

struct RecordingTranscriptionSheet: View {
  let item: MeetingLibraryItem
  let submit: ([MeetingRecordingTrack]) -> Bool
  @Environment(\.dismiss) private var dismiss
  @State private var tracks: [MeetingRecordingTrack]?
  @State private var selection = Set<AudioSource>()
  @State private var changed = false

  private var selected: [MeetingRecordingTrack] {
    (tracks ?? []).filter { selection.contains($0.source) }
  }

  private func duration(_ seconds: TimeInterval) -> String {
    TranscriptAnchor(seconds: max(1, seconds.rounded())).timecode
  }

  var body: some View {
    VStack(alignment: .leading, spacing: 18) {
      HStack(spacing: 12) {
        Image(systemName: "waveform")
          .font(.system(size: 22, weight: .medium))
          .frame(width: 46, height: 46)
          .foregroundStyle(Tokens.V1.Color.accent)
          .background(Tokens.Color.acSoft, in: RoundedRectangle(cornerRadius: 14))
        VStack(alignment: .leading, spacing: 4) {
          Text(item.hasAuthoritativeTranscript ? "重新转写录音" : "用录音转写")
            .font(.system(size: 19, weight: .semibold))
          Text(item.title).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
        }
      }
      VStack(alignment: .leading, spacing: 10) {
        Text("选择要转写的音轨").font(.headline)
        if let tracks {
          if tracks.isEmpty {
            Text("没有可读取的录音，请确认原文件仍在本机。").foregroundStyle(.secondary)
          } else {
            VStack(spacing: 0) {
              ForEach(tracks, id: \.source) { track in
                if track != tracks.first { Divider() }
                Toggle(isOn: Binding(get: { selection.contains(track.source) }, set: { selected in
                  if selected { selection.insert(track.source) } else { selection.remove(track.source) }
                })) {
                  HStack {
                    Label(track.label, systemImage: track.source == .me ? "mic" : "speaker.wave.2")
                    Spacer()
                    if !track.supported { Text("需小于 5 小时").foregroundStyle(Tokens.V1.Color.warn) }
                    Text(duration(track.duration)).monospacedDigit().foregroundStyle(.secondary)
                  }
                  .contentShape(Rectangle())
                }
                .disabled(!track.supported)
                .padding(12)
              }
            }
            .background(Tokens.Color.card, in: RoundedRectangle(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).stroke(Tokens.Color.line))
          }
        } else {
          HStack { ProgressView().controlSize(.small); Text("正在读取本地录音…") }
        }
      }
      VStack(alignment: .leading, spacing: 8) {
        Text("豆包录音文件识别 2.0").font(.headline)
        Text("确认后将所选音轨上传至火山引擎。每条音轨按时长单独计费，适用账号的免费额度和资源包。")
        Text(item.hasAuthoritativeTranscript
          ? "成功后将备份原稿和人物标注，再用所选音轨的结果替换全文。请重新核对人名和排除范围，已有纪要不会自动更新。"
          : "结果保存在本场会议中，原录音、笔记和项目归属都会保留。")
      }
      .foregroundStyle(Tokens.V1.Color.ink2)
      .fixedSize(horizontal: false, vertical: true)
      if changed { Text("会议状态已变化，请关闭后重试。").foregroundStyle(Tokens.V1.Color.warn) }
      Divider()
      HStack {
        Text("合计 \(duration(selected.reduce(0) { $0 + $1.duration }))")
          .monospacedDigit().foregroundStyle(.secondary).opacity(selected.isEmpty ? 0 : 1)
        Spacer()
        Button("取消") { dismiss() }.buttonStyle(.v1Outline).keyboardShortcut(.cancelAction)
        Button("上传并转写") {
          if submit(selected) { dismiss() } else { changed = true }
        }
        .buttonStyle(.v1Primary)
        .disabled(selected.isEmpty || changed)
        .runtimeAccessibilityIdentifier("transcript.recording.submit")
      }
    }
    .padding(24)
    .frame(width: 478)
    .task {
      let available = await MeetingRecordingTrack.available(at: item.paths)
      guard !Task.isCancelled else { return }
      tracks = available
      selection = Set(available.filter(\.supported).map(\.source))
    }
  }
}
