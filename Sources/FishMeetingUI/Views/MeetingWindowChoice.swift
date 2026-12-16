import AppKit
import FishMeetingCore
@preconcurrency import ScreenCaptureKit
import SwiftUI

/// Both picker paths use the same policy. Do not derive eligibility from a
/// meeting app allowlist or from the window title (a web class can be any site).
struct MeetingWindowChoice: Identifiable, Equatable, Sendable {
  let id: CGWindowID
  let pid: pid_t
  let application: String
  let title: String
  let size: CGSize

  static var excludedBundleIDs: [String] {
    Array(Set([FishMeetingUpgrade.bundleID, Bundle.main.bundleIdentifier].compactMap { $0 }
      + ["com.apple.dock", "com.apple.controlcenter", "com.apple.windowmanager",
         "com.apple.WindowManager", "com.apple.systemuiserver", "com.apple.WindowServer"]))
  }

  init?(id: CGWindowID, pid: pid_t, bundle: String, application: String, title: String?,
        layer: Int, size: CGSize) {
    guard id != 0, pid > 0, pid != ProcessInfo.processInfo.processIdentifier,
          !Self.excludedBundleIDs.contains(bundle), layer >= 0,
          size.width.isFinite, size.height.isFinite, size.width >= 160, size.height >= 90
    else { return nil }
    self.id = id
    self.pid = pid
    self.size = size
    let name = application.trimmingCharacters(in: .whitespacesAndNewlines)
    self.application = name.isEmpty ? "应用窗口" : name
    let value = title?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
    self.title = value.isEmpty ? self.application : value
  }

  init?(_ window: SCWindow) {
    guard let owner = window.owningApplication else { return nil }
    self.init(id: window.windowID, pid: owner.processID, bundle: owner.bundleIdentifier,
              application: owner.applicationName, title: window.title,
              layer: Int(window.windowLayer), size: window.frame.size)
  }

  func matches(_ search: String) -> Bool {
    let word = search.trimmingCharacters(in: .whitespacesAndNewlines)
    return word.isEmpty || application.localizedCaseInsensitiveContains(word)
      || title.localizedCaseInsensitiveContains(word)
  }

  static func sorted(_ choices: [Self]) -> [Self] {
    choices.sorted {
      if $0.application != $1.application {
        return $0.application.localizedStandardCompare($1.application) == .orderedAscending
      }
      let first = $0.size.width * $0.size.height
      let second = $1.size.width * $1.size.height
      return first == second ? $0.id < $1.id : first > second
    }
  }
}

struct WindowChooser: View {
  let session: RecordingSession
  @Environment(\.dismiss) private var dismiss
  @State private var windows: [CGWindowID: SCWindow] = [:]
  @State private var choices: [MeetingWindowChoice] = []
  @State private var loading = true
  @State private var denied = false
  @State private var refresh = 0
  @State private var search = ""
  @State private var hovered: CGWindowID?
  private typealias Palette = Tokens.V1.Color

  var body: some View {
    VStack(alignment: .leading, spacing: 14) {
      Label("选择截屏窗口", systemImage: "camera").font(.system(size: 18, weight: .semibold))
      Text("只捕获所选窗口。网页会议或网课建议单独开窗，切换标签页也会改变捕获的画面。")
        .font(Tokens.V1.Text.body.font).foregroundStyle(Palette.ink2)
        .fixedSize(horizontal: false, vertical: true)
      HStack(spacing: 8) {
        Image(systemName: "magnifyingglass").foregroundStyle(Palette.ink3)
        TextField("搜索应用或窗口标题", text: $search).textFieldStyle(.plain)
          .runtimeAccessibilityIdentifier("picture.search")
        if !search.isEmpty {
          Button { search = "" } label: { Image(systemName: "xmark.circle.fill") }
            .buttonStyle(.plain).accessibilityLabel("清空搜索")
        }
      }
      .padding(.horizontal, 11).frame(height: 36)
      .background(Palette.raised, in: RoundedRectangle(cornerRadius: 10))
      .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Palette.controlRule))
      results.frame(maxWidth: .infinity).frame(height: 270)
      HStack {
        Button("刷新") { refresh += 1 }.buttonStyle(.v1Outline).disabled(loading)
        if #available(macOS 15.2, *) {
          Button("系统选窗") {
            dismiss()
            MeetingPicture.shared.chooseOnce(session)
          }.buttonStyle(.v1Outline)
        }
        Spacer()
        Button("取消") { dismiss() }.keyboardShortcut(.cancelAction).buttonStyle(.v1Outline)
      }
    }
    .padding(22).frame(width: 520).background(Palette.paper)
    .task(id: refresh) { await reload() }
  }

  @ViewBuilder private var results: some View {
    let visible = choices.filter { $0.matches(search) }
    if loading {
      ProgressView("正在查找窗口…").controlSize(.small)
    } else if denied {
      VStack(spacing: 12) {
        Text("请允许 FishMeeting 访问「屏幕与系统音频录制」，然后刷新。")
        Button("打开系统设置") {
          if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture") {
            NSWorkspace.shared.open(url)
          }
        }.buttonStyle(.v1Outline)
      }
    } else if visible.isEmpty {
      Text(choices.isEmpty ? "请打开会议或网课窗口，取消最小化后刷新。" : "没有匹配的窗口，请换个关键词。")
        .foregroundStyle(Palette.ink3)
    } else {
      ScrollView {
        LazyVStack(spacing: 6) {
          ForEach(visible) { item in
            Button {
              guard let window = windows[item.id] else { return }
              MeetingPicture.shared.start(window, session: session)
              dismiss()
            } label: {
              MeetingWindowRow(item: item, hovered: hovered == item.id)
            }
            .buttonStyle(.plain)
            .onHover { hover in hovered = hover ? item.id : nil }
            .help(item.application + " · " + item.title)
            .runtimeAccessibilityIdentifier("picture.window.\(item.id)")
          }
        }
      }
    }
  }

  private func reload() async {
    loading = true
    do {
      let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
      guard !Task.isCancelled else { return }
      var current: [CGWindowID: SCWindow] = [:]
      let result = content.windows.compactMap { window -> MeetingWindowChoice? in
        guard let item = MeetingWindowChoice(window) else { return nil }
        current[item.id] = window
        return item
      }
      windows = current
      choices = MeetingWindowChoice.sorted(result)
      denied = false
    } catch {
      guard !Task.isCancelled else { return }
      denied = true
    }
    loading = false
  }
}

struct MeetingWindowRow: View {
  let item: MeetingWindowChoice
  let hovered: Bool
  private typealias Palette = Tokens.V1.Color
  var body: some View {
    HStack(spacing: 11) {
      if let icon = NSRunningApplication(processIdentifier: item.pid)?.icon {
        Image(nsImage: icon).resizable().frame(width: 30, height: 30)
      } else {
        Image(systemName: "macwindow").frame(width: 30)
      }
      VStack(alignment: .leading, spacing: 3) {
        Text(item.title).font(Tokens.V1.Text.strong.font).lineLimit(1).truncationMode(.middle)
        Text([item.title == item.application ? nil : item.application,
              "\(Int(item.size.width)) × \(Int(item.size.height))"].compactMap { $0 }.joined(separator: " · "))
          .font(Tokens.V1.Text.meta.font).lineLimit(1).foregroundStyle(Palette.ink3)
      }
      Spacer(minLength: 6)
      Image(systemName: "camera").foregroundStyle(hovered ? Palette.accent : Palette.ink3)
    }
    .foregroundStyle(Palette.ink)
    .padding(.horizontal, 12).frame(height: 58)
    .background(hovered ? Palette.accentSoft : Palette.raised, in: RoundedRectangle(cornerRadius: 11))
    .contentShape(Rectangle())
  }
}
