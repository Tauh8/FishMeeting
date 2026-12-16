import AppKit
import FishMeetingCore
import SwiftUI

struct ReminderReceiptView: View {
  let receipt: MeetingReminderReceipt
  @ObservedObject var tool: MeetingReminderTool
  let directory: URL?
  let jump: (TimeInterval) -> Void
  @AppStorage(AssistantPreference.privacy) private var hidden = false

  var body: some View {
    if let id = receipt.id, let hit = tool.hits.first(where: { $0.id == id }) {
      VStack(alignment: .leading, spacing: 7) {
        Label("已提醒 · \(hit.reminder.title)", systemImage: "bell.badge.fill")
          .font(.callout.weight(.medium)).foregroundStyle(Color.accentColor)
        if !hidden { Text(hit.quote).textSelection(.enabled).lineLimit(3) }
        HStack(spacing: 12) {
          Button(MeetingQATimeLabel.format(hit.time)) { jump(hit.time) }.monospacedDigit()
          Button("回听") {
            if !AssistantWindow.shared.replay(hit.time, in: directory) { jump(hit.time) }
          }
          Button("追问") { AssistantRuntime.shared.askAbout(hit) }
        }.buttonStyle(.plain).foregroundStyle(Color.accentColor).font(.caption)
      }.padding(10).frame(maxWidth: .infinity, alignment: .leading)
        .background(Tokens.V1.Color.accentSoft, in: .rect(cornerRadius: 12))
    } else if let id = receipt.id {
      if let watch = tool.pending.first(where: { $0.id == id }) {
        let paused = tool.paused || (hidden && watch.condition.usesModel)
        VStack(alignment: .leading, spacing: 7) {
          Text(receipt.message).fixedSize(horizontal: false, vertical: true)
          HStack {
            Label(paused ? "已暂停" : "等待中", systemImage: paused ? "pause.circle" : "bell")
              .foregroundStyle(paused ? Color.secondary : Color.accentColor)
            Spacer()
            Button("取消提醒") { tool.cancel(id) }.buttonStyle(.plain).foregroundStyle(.secondary)
          }.font(.caption)
          if !paused && watch.condition.usesModel, let notice = tool.modelNotice {
            Text(notice).font(.caption).foregroundStyle(Tokens.V1.Color.warn)
          }
        }
      } else {
        Label(tool.directory == directory ? "已取消提醒" : "本场提醒已结束", systemImage: "bell.slash")
          .font(.callout).foregroundStyle(.secondary)
      }
    } else {
      Text(receipt.message).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
    }
  }
}

struct ReminderMenu: View {
  @ObservedObject var tool: MeetingReminderTool
  @ObservedObject var controller: MeetingQAController
  let directory: URL?
  @State private var open = false
  @AppStorage(AssistantPreference.privacy) private var hidden = false

  var body: some View {
    if let directory, tool.directory == directory.standardizedFileURL {
      Button { open.toggle() } label: {
        HStack(spacing: 3) {
          Image(systemName: tool.pending.isEmpty ? "bell" : "bell.fill")
          if !tool.pending.isEmpty { Text("\(tool.pending.count)").monospacedDigit() }
        }.foregroundStyle(tool.pending.isEmpty ? Color.primary : Color.accentColor)
      }
      .help("设置或管理本场事件提醒")
      .accessibilityLabel("本场事件提醒，等待中 \(tool.pending.count) 项")
      .popover(isPresented: $open) {
        VStack(alignment: .leading, spacing: 12) {
          HStack {
            Label("事件提醒", systemImage: "bell").font(.headline)
            Spacer()
          }
          ForEach(tool.pending) { watch in
            HStack {
              VStack(alignment: .leading, spacing: 3) {
                Text(watch.title).lineLimit(2).help(watch.title)
                let paused = tool.paused || (hidden && watch.condition.usesModel)
                Text(paused ? "已暂停" : watch.condition.usesModel ? "实时纪要判断" : "本机匹配")
                  .font(.caption).foregroundStyle(.secondary)
              }
              Spacer()
              Button("取消") { tool.cancel(watch.id) }.foregroundStyle(Color.accentColor)
                .accessibilityLabel("取消\(watch.title)提醒")
            }
          }
          if !tool.pending.isEmpty { Divider() }
          if !hidden, let hit = tool.hits.last {
            Button {
              open = false
              controller.runtime.askAbout(hit)
            } label: {
              Label("最近提醒 · \(hit.reminder.title)  ›", systemImage: "checkmark.circle").lineLimit(1)
            }.foregroundStyle(Color.accentColor)
          }
          Text("试试这样说").font(.caption).foregroundStyle(.secondary)
          ForEach(["开始点名时提醒我", "提到预算时提醒我", "确定上线日期后提醒我"], id: \.self) { example in
            Button {
              controller.draft = example
              open = false
              controller.requestFocus()
            } label: {
              HStack { Text(example); Spacer(); Image(systemName: "arrow.up.left") }
                .contentShape(Rectangle())
            }.disabled(!controller.draft.isEmpty)
          }
          Text("点名和关键词在本机匹配。其他条件随快总结交给模型判断，可能延迟或漏报。")
            .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }.buttonStyle(.plain).frame(width: 275).padding(16)
      }
    }
  }
}

/// A nonactivating banner remains visible when the meeting app owns keyboard focus.
@MainActor
final class EventReminderPanel {
  private var panel: NSPanel?
  private var timeout: Task<Void, Never>?
  private let chime = SystemNameAlertSound()

  func close() {
    timeout?.cancel()
    timeout = nil
    chime.stop()
    panel?.orderOut(nil)
    panel?.contentView = nil
    panel = nil
  }

  func show(_ hit: MeetingReminderHit, runtime: AssistantRuntime, sound: Bool) {
    close()
    guard let screen = NSScreen.main else { return }
    let frame = screen.visibleFrame
    let banner = NSPanel(contentRect: .init(x: frame.maxX - 376, y: frame.maxY - 164, width: 356, height: 144),
      styleMask: [.nonactivatingPanel, .borderless], backing: .buffered, defer: false)
    banner.isReleasedWhenClosed = false
    banner.level = .floating
    banner.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
    banner.hidesOnDeactivate = false
    banner.isOpaque = false
    banner.backgroundColor = .clear
    banner.sharingType = .none
    banner.contentView = NSHostingView(rootView: EventReminderBanner(hit: hit,
      hidden: runtime.privacyEnabled(), ask: { [weak runtime] in runtime?.askAbout(hit) },
      dismiss: { [weak self] in self?.close() }))
    panel = banner
    banner.orderFrontRegardless()
    if sound { chime.play() }
    timeout = Task { [weak self] in
      do { try await Task.sleep(for: .seconds(18)) } catch { return }
      self?.close()
    }
  }
}

struct EventReminderBanner: View {
  let hit: MeetingReminderHit
  let hidden: Bool
  let ask: () -> Void
  let dismiss: () -> Void

  var body: some View {
    VStack(alignment: .leading, spacing: 8) {
      HStack {
        Label("会议助手", systemImage: "bell.badge.fill").foregroundStyle(Color.accentColor)
        Spacer()
        Text(MeetingQATimeLabel.format(hit.time)).monospacedDigit().foregroundStyle(.secondary)
      }.font(.caption.weight(.medium))
      Text(hidden ? "你关注的事件有了新进展" : hit.reminder.title)
        .font(.headline).lineLimit(1)
      if !hidden { Text(hit.quote).lineLimit(2).font(.callout).foregroundStyle(.secondary) }
      Spacer(minLength: 0)
      HStack(spacing: 12) {
        Button("问助手", action: ask).buttonStyle(.plain).foregroundStyle(Color.accentColor)
        Spacer()
        Button("知道了", action: dismiss).buttonStyle(.bordered)
      }.controlSize(.small)
    }.padding(14).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
      .background(.regularMaterial, in: .rect(cornerRadius: 16))
      .overlay(RoundedRectangle(cornerRadius: 16).stroke(.quaternary))
  }
}
