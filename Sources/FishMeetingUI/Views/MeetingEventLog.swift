import FishMeetingCore
import SwiftUI

/// Log entries use the same elapsed time as the transcript, including sleep pauses.
/// Only closed reason codes determine navigation. A previous failure says nothing
/// about the validity of the user's current credentials.
struct MeetingLogEntry {
  let seconds: TimeInterval
  let timestamp: String
  let message: String
  let link: Link?

  struct Link: Equatable {
    let title: String
    let pane: ProviderSettingsView.Pane

    init?(_ record: InMeetingFailureRecord) {
      switch record.kind {
      case .liveTranscriber:
        pane = .live
        switch record.transcriptionIssue {
        case .missingKey, .keyAccess, .missingModel, .configuration:
          title = "配置实时转写"
        case .rejected, nil:
          title = "查看转写设置"
        default: return nil
        }
      case .liveSummary:
        switch record.summaryIssue {
        case .missingKey, .authentication, .permission, .chatGPTSignIn, .insecureEndpoint, .httpsRequired:
          pane = .providers
          title = "配置服务商"
        case .missingModel, .configuration, .unsupported:
          pane = .models
          title = "配置模型"
        default: return nil
        }
      case .microphoneSilent, .systemAudio: return nil
      }
    }
  }

  init(record: InMeetingFailureRecord, start: Date, pauses: [SleepPause]) {
    let first = SleepPause.meetingElapsed(at: record.firstAt, startedAt: start, pauses: pauses)
    seconds = SleepPause.meetingElapsed(at: record.lastAt, startedAt: start, pauses: pauses)
    let from = CaptureLegFailure.timecode(secondsIntoMeeting: first) ?? ""
    let to = CaptureLegFailure.timecode(secondsIntoMeeting: seconds) ?? ""
    timestamp = record.count > 1 && from != to ? "\(from) – \(to)" : from
    let reason = record.causeText.map { " · " + $0 } ?? ""
    let count = record.count > 1 ? "（共 \(record.count) 次）" : ""
    message = record.title + reason + count
    link = Link(record)
  }

  init?(recovered gap: CaptureInterruption) {
    guard let end = gap.recoveredSecondsIntoMeeting else { return nil }
    seconds = end
    timestamp = [gap.lastGoodTimecode, gap.recoveredTimecode].compactMap { $0 }.joined(separator: " – ")
    message = gap.legDisplayName + "采集中断后已恢复"
    link = nil
  }

  static func entries(for item: MeetingLibraryItem) -> [Self] {
    let events = item.inMeetingFailures.map {
      Self(record: $0, start: item.startedAt, pauses: item.sleepPauses)
    }
    let recovered = item.captureInterruptions.compactMap(Self.init(recovered:))
    return (events + recovered).sorted { $0.seconds > $1.seconds }
  }
}

struct MeetingSettingsLink: View {
  @Environment(\.llmRecoveryServices) private var services
  let title: String
  let pane: ProviderSettingsView.Pane

  init(_ title: String, pane: ProviderSettingsView.Pane) {
    self.title = title
    self.pane = pane
  }

  var body: some View {
    if let services {
      Button {
        services.navigate(RecoverySettingsRequest(pane: pane))
      } label: {
        HStack(spacing: 3) {
          Text(title)
          Image(systemName: "arrow.up.right").imageScale(.small)
        }
        .font(Tokens.V1.Text.meta.font.weight(.medium))
        .foregroundStyle(Tokens.V1.Color.accent)
        .padding(.vertical, 4)
        .contentShape(Rectangle())
      }
      .buttonStyle(.plain)
      .fixedSize()
      .help("打开「模型与服务 → \(pane.rawValue)」")
      .runtimeAccessibilityIdentifier("meeting.log.settings.\(pane.id)")
    }
  }
}

struct MeetingEventLog: View {
  let entries: [MeetingLogEntry]
  @State private var expanded = false

  var body: some View {
    if let first = entries.first(where: { $0.link != nil }) ?? entries.first {
      VStack(alignment: .leading, spacing: 4) {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
          if entries.count > 1 {
            Button {
              expanded.toggle()
            } label: {
              HStack(spacing: 4) {
                Image(systemName: expanded ? "chevron.down" : "chevron.right").imageScale(.small)
                Text(expanded ? "收起日志 (\(entries.count))" : "全部日志 (\(entries.count))")
              }
              .padding(.vertical, 4).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .fixedSize()
            .foregroundStyle(Tokens.V1.Color.accent)
            .runtimeAccessibilityIdentifier("meeting.log.toggle")
          } else {
            Label("会议日志", systemImage: "list.bullet.rectangle")
              .foregroundStyle(Tokens.V1.Color.ink3)
              .fixedSize()
          }
          if !expanded { row(first) }
        }
        if expanded {
          if entries.count <= 4 {
            rows.fixedSize(horizontal: false, vertical: true)
          } else {
            ScrollView { rows.frame(maxWidth: .infinity, alignment: .leading) }
              .frame(height: 114)
              .scrollIndicators(.visible)
          }
        }
      }
      .font(Tokens.V1.Text.meta.font)
      .padding(.vertical, 2)
      .runtimeAccessibilityIdentifier("meeting.log")
    }
  }

  private var rows: some View {
    VStack(alignment: .leading, spacing: 5) {
      ForEach(entries.indices, id: \.self) { index in
        row(entries[index])
      }
    }
  }

  private func row(_ entry: MeetingLogEntry) -> some View {
    HStack(alignment: .firstTextBaseline, spacing: 10) {
      Text(entry.timestamp)
        .monospacedDigit()
        .foregroundStyle(Tokens.V1.Color.ink3)
        .fixedSize()
        .help("从会议开始计算的时间，重复事件显示首次和末次时间")
      Text(entry.message)
        .foregroundStyle(Tokens.V1.Color.ink2)
        .fixedSize(horizontal: false, vertical: true)
        .textSelection(.enabled)
      if let link = entry.link {
        MeetingSettingsLink(link.title, pane: link.pane)
      }
    }
  }
}
