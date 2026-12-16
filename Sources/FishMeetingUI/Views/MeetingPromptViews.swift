import AppKit
import FishMeetingCore
import SwiftUI

/// 会议提醒胶囊（设计系统「会议提醒胶囊」）：和点名强提醒同一套深色胶囊，
/// 图标 + App 名 + 时间，后面跟按钮。开始提醒与结束提醒两种。
struct MeetingPromptCapsule: View {
  let prompt: MeetingPrompt
  let icon: NSImage?
  let canExclude: Bool
  var selectedProject: String?
  var choosingProject = false
  var onProject: () -> Void = {}
  var selectedWindow: UInt32?
  var onWindow: () -> Void = {}
  var onStart: () -> Void = {}
  var onIgnore: () -> Void = {}
  var onNever: () -> Void = {}
  var onEnd: () -> Void = {}
  var onContinue: () -> Void = {}
  var onDiscard: () -> Void = {}
  var onScopeSwitch: () -> Void = {}
  var onScopeDismiss: () -> Void = {}
  var showsShadow = true

  @ViewBuilder
  var body: some View {
    if showsShadow {
      capsule
        .tokenShadow(Tokens.V1.Shadow.floatNear)
        .tokenShadow(Tokens.V1.Shadow.floatFar)
    } else {
      capsule
    }
  }

  private var capsule: some View {
    HStack(spacing: Tokens.V1.Space.sm) {
      appIcon
      label
      Rectangle()
        .fill(Tokens.V1.Color.handleRule2)
        .frame(width: Tokens.V1.Size.controlRuleWidth, height: Tokens.V1.Space.md)
        .accessibilityHidden(true)
      buttons
    }
    .padding(.leading, Tokens.V1.Space.sm)
    .padding(.trailing, Tokens.V1.Space.s2xs)
    .frame(height: MeetingPresenceMetrics.strongPillHeight)
    .background(Tokens.V1.Color.handle, in: Capsule())
    .overlay {
      Capsule().strokeBorder(
        Tokens.V1.Color.handleRule, lineWidth: Tokens.V1.Size.controlRuleWidth)
    }
    .fixedSize()
    .runtimeAccessibilityIdentifier("meeting-prompt.capsule")
  }

  @ViewBuilder
  private var appIcon: some View {
    if let icon {
      Image(nsImage: icon)
        .resizable()
        .frame(width: Tokens.V1.Size.controlSm, height: Tokens.V1.Size.controlSm)
        .accessibilityHidden(true)
    } else {
      Image(systemName: "waveform")
        .font(.system(size: Tokens.V1.Text.micro.size, weight: .semibold))
        .foregroundStyle(Tokens.V1.Color.handleAccent)
        .frame(width: Tokens.V1.Size.controlSm, height: Tokens.V1.Size.controlSm)
        .accessibilityHidden(true)
    }
  }

  @ViewBuilder
  private var label: some View {
    let name = prompt.info.app.displayName
    switch prompt {
    case .start(let info):
      let time = ChineseDateText.time(info.startedAt)
      HStack(spacing: Tokens.V1.Space.s2xs) {
        Text(info.scene ?? name)
          .fontWeight(.semibold)
          .lineLimit(1)
          .truncationMode(.tail)
          .frame(maxWidth: Tokens.V1.Size.promptNameMaxWidth, alignment: .leading)
          .help(name)
        Text(info.scene == nil ? "\(time) 开始通话" : time)
          .lineLimit(1)
        // 浏览器会议只能按整个浏览器录，开始前写明（不写就是录完才发现录了别的标签页）。
        if MeetingBrowsers.isBrowser(appKey: info.app.key) {
          Text("会录整个浏览器的声音")
            .font(Tokens.V1.Text.meta.font)
            .foregroundStyle(Tokens.V1.Color.handleAccent)
            .lineLimit(1)
            .runtimeAccessibilityIdentifier("meeting-prompt.browser-note")
        }
      }
      .font(Tokens.V1.Text.body.font)
      .foregroundStyle(Tokens.V1.Color.handleInk)
      .accessibilityElement(children: .combine)
      .accessibilityLabel(
        "\(info.scene ?? name) 从 \(time) 开始"
          + (MeetingBrowsers.isBrowser(appKey: info.app.key) ? "，会录整个浏览器的声音" : ""))
      .runtimeAccessibilityIdentifier("meeting-prompt.start.label")
    case .scopeSilent, .scopeIdle:
      Text(prompt.quietText ?? "")
        .lineLimit(1)
        .truncationMode(.tail)
        .font(Tokens.V1.Text.body.font)
        .foregroundStyle(Tokens.V1.Color.handleInk)
        .runtimeAccessibilityIdentifier(prompt.scopeLabelIdentifier)
    case .scopeFallback, .scopeFailed:
      let text = prompt.scopeText
      HStack(spacing: Tokens.V1.Space.s2xs) {
        Text(name)
          .fontWeight(.semibold)
          .lineLimit(1)
          .truncationMode(.tail)
          .frame(maxWidth: Tokens.V1.Size.promptNameMaxWidth, alignment: .leading)
          .help(name)
        Text(text)
          .lineLimit(1)
      }
      .font(Tokens.V1.Text.body.font)
      .foregroundStyle(Tokens.V1.Color.handleInk)
      .accessibilityElement(children: .combine)
      .accessibilityLabel("\(name) \(text)")
      .runtimeAccessibilityIdentifier(prompt.scopeLabelIdentifier)
    case .stop:
      HStack(spacing: Tokens.V1.Space.s2xs) {
        Text(name)
          .fontWeight(.semibold)
          .lineLimit(1)
          .truncationMode(.tail)
          .frame(maxWidth: Tokens.V1.Size.promptNameMaxWidth, alignment: .leading)
          .help(name)
        Text("通话已结束，结束记录？")
          .lineLimit(1)
      }
      .font(Tokens.V1.Text.body.font)
      .foregroundStyle(Tokens.V1.Color.handleInk)
      .accessibilityElement(children: .combine)
      .accessibilityLabel("\(name) 通话已结束，结束记录？")
      .runtimeAccessibilityIdentifier("meeting-prompt.stop.label")
    }
  }

  @ViewBuilder
  private var buttons: some View {
    HStack(spacing: Tokens.V1.Space.s2xs) {
      switch prompt {
      case .start(let info):
        Button(action: onProject) {
          HStack(spacing: 5) {
            Image(systemName: selectedProject == nil ? "folder" : "folder.fill")
            Text(selectedProject ?? "选择项目")
              .lineLimit(1).truncationMode(.middle).frame(maxWidth: 132)
            Image(systemName: choosingProject ? "chevron.up" : "chevron.down").font(.system(size: 9, weight: .bold))
          }
          .font(Tokens.V1.Text.label.font)
          .padding(.horizontal, 9).frame(height: Tokens.V1.Size.controlSm)
          .foregroundStyle(selectedProject == nil ? Tokens.V1.Color.handleInk : Tokens.V1.Color.handleAccent)
          .background(Tokens.V1.Color.handleRule2, in: Capsule())
          .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .help(selectedProject.map { "使用「\($0)」的项目词典" } ?? "选择项目，也可以直接开始使用通用词典")
        .accessibilityLabel("选择项目")
        .accessibilityValue(selectedProject ?? "未选择，使用通用词典")
        .runtimeAccessibilityIdentifier("meeting-prompt.project")
        if !info.windows.isEmpty {
          Button(action: onWindow) {
            HStack(spacing: 5) {
              Image(systemName: selectedWindow == nil ? "camera" : "camera.fill")
              Text(selectedWindow != nil ? "自动截屏" : (info.windows.count > 1 ? "选择窗口" : "不截屏"))
              if info.windows.count > 1 {
                Image(systemName: "chevron.down").font(.system(size: 9, weight: .bold))
              }
            }
            .font(Tokens.V1.Text.label.font)
            .foregroundStyle(selectedWindow == nil ? Tokens.V1.Color.handleInk : Tokens.V1.Color.handleAccent)
            .padding(.horizontal, 9).frame(height: Tokens.V1.Size.controlSm)
            .background(Tokens.V1.Color.handleRule2, in: Capsule())
            .contentShape(Capsule())
          }
          .buttonStyle(.plain)
          .help(info.windows.first { $0.id == selectedWindow }.map { "录制时自动截屏 · " + $0.title }
            ?? "选择窗口，录制时自动截取翻页画面")
          .accessibilityLabel("会议截屏")
          .accessibilityValue(selectedWindow != nil ? "自动截屏" : "不截屏")
          .runtimeAccessibilityIdentifier("meeting-prompt.picture")
        }
        Button("开始记录", action: onStart)
          .buttonStyle(PromptCapsuleButtonStyle(role: .main))
          .runtimeAccessibilityIdentifier("meeting-prompt.start")
        Button("忽略", action: onIgnore)
          .buttonStyle(PromptCapsuleButtonStyle(role: .quiet))
          .runtimeAccessibilityIdentifier("meeting-prompt.ignore")
        if canExclude {
          Button("不再提醒此 App", action: onNever)
            .buttonStyle(PromptCapsuleButtonStyle(role: .quiet))
            .runtimeAccessibilityIdentifier("meeting-prompt.never")
        }
      case .scopeSilent, .scopeIdle:
        Button("改录全部系统声音", action: onScopeSwitch)
          .buttonStyle(PromptCapsuleButtonStyle(role: .main))
          .runtimeAccessibilityIdentifier("meeting-prompt.scope-switch")
        Button("不用", action: onScopeDismiss)
          .buttonStyle(PromptCapsuleButtonStyle(role: .quiet))
          .runtimeAccessibilityIdentifier("meeting-prompt.scope-dismiss")
      case .scopeFallback, .scopeFailed:
        Button("知道了", action: onScopeDismiss)
          .buttonStyle(PromptCapsuleButtonStyle(role: .quiet))
          .runtimeAccessibilityIdentifier("meeting-prompt.scope-ack")
      case .stop:
        Button("结束记录", action: onEnd)
          .buttonStyle(PromptCapsuleButtonStyle(role: .main))
          .runtimeAccessibilityIdentifier("meeting-prompt.end")
        Button("继续记录", action: onContinue)
          .buttonStyle(PromptCapsuleButtonStyle(role: .quiet))
          .runtimeAccessibilityIdentifier("meeting-prompt.continue")
        // 最不醒目、排在最后：删的是真录音，点了先走主窗的废弃确认。
        Button("废弃", action: onDiscard)
          .buttonStyle(PromptCapsuleButtonStyle(role: .quiet))
          .help("这场不需要：停止录音并删除，不生成纪要")
          .runtimeAccessibilityIdentifier("meeting-prompt.discard")
      }
    }
  }
}

/// 暂停提问（设计系统「电脑睡眠暂停」「主动暂停」）：合盖醒来后仍在暂停，或主动暂停满 15 分钟、
/// 被跟踪的通话在暂停中结束、主动暂停中合盖醒来。和会议提醒胶囊同一块深色胶囊；月亮（合盖）或暂停字形
/// （主动）占 App 图标的位置，后面没有 App 名。主按钮是「结束记录」（Shaobo 2026-12-07 定）。
/// 10:42 是暂停那一刻的钟点，按显示时区。
struct SleepPausePromptCapsule: View {
  let prompt: PausePrompt
  var onEnd: () -> Void = {}
  var onContinue: () -> Void = {}
  var showsShadow = true

  @ViewBuilder
  var body: some View {
    if showsShadow {
      capsule
        .tokenShadow(Tokens.V1.Shadow.floatNear)
        .tokenShadow(Tokens.V1.Shadow.floatFar)
    } else {
      capsule
    }
  }

  static func text(sleptAt: Date, cause: SleepPause.Cause = .sleep) -> String {
    let recorded = "录音已在 \(ChineseDateText.time(sleptAt)) 暂停"
    return cause == .manual ? recorded : "电脑睡眠，\(recorded)"
  }

  private var capsule: some View {
    let text = Self.text(sleptAt: prompt.sleptAt, cause: prompt.cause)
    return HStack(spacing: Tokens.V1.Space.sm) {
      Image(systemName: prompt.cause == .manual ? "pause.fill" : "moon.fill")
        .font(.system(size: Tokens.V1.Text.micro.size, weight: .semibold))
        .foregroundStyle(Tokens.V1.Color.handleAccent)
        .frame(width: Tokens.V1.Size.controlSm, height: Tokens.V1.Size.controlSm)
        .accessibilityHidden(true)
      Text(text)
        .font(Tokens.V1.Text.body.font)
        .foregroundStyle(Tokens.V1.Color.handleInk)
        .lineLimit(1)
        .fixedSize()
        .accessibilityLabel(text)
        .runtimeAccessibilityIdentifier("meeting-prompt.sleep.label")
      Rectangle()
        .fill(Tokens.V1.Color.handleRule2)
        .frame(width: Tokens.V1.Size.controlRuleWidth, height: Tokens.V1.Space.md)
        .accessibilityHidden(true)
      HStack(spacing: Tokens.V1.Space.s2xs) {
        Button("结束记录", action: onEnd)
          .buttonStyle(PromptCapsuleButtonStyle(role: .main))
          .runtimeAccessibilityIdentifier("meeting-prompt.sleep.end")
        Button("继续记录", action: onContinue)
          .buttonStyle(PromptCapsuleButtonStyle(role: .quiet))
          .runtimeAccessibilityIdentifier("meeting-prompt.sleep.continue")
      }
    }
    .padding(.leading, Tokens.V1.Space.sm)
    .padding(.trailing, Tokens.V1.Space.s2xs)
    .frame(height: MeetingPresenceMetrics.strongPillHeight)
    .background(Tokens.V1.Color.handle, in: Capsule())
    .overlay {
      Capsule().strokeBorder(
        Tokens.V1.Color.handleRule, lineWidth: Tokens.V1.Size.controlRuleWidth)
    }
    .fixedSize()
    .runtimeAccessibilityIdentifier("meeting-prompt.capsule")
  }
}

/// 深色胶囊里的按钮：主按钮是亮青实底深字，安静按钮只有浅字，悬停时铺一层细白。文字不换行。
private struct PromptCapsuleButtonStyle: ButtonStyle {
  enum Role { case main, quiet }
  let role: Role

  func makeBody(configuration: Configuration) -> some View {
    PromptButtonBody(configuration: configuration, role: role)
  }

  private struct PromptButtonBody: View {
    let configuration: ButtonStyleConfiguration
    let role: Role
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var isHovering = false

    var body: some View {
      configuration.label
        .font(Tokens.V1.Text.label.font)
        .lineLimit(1)
        .fixedSize()
        .foregroundStyle(role == .main ? Tokens.V1.Color.handle : Tokens.V1.Color.handleInk)
        .padding(.horizontal, Tokens.V1.Space.sm)
        .frame(height: Tokens.V1.Size.controlSm)
        .background(
          role == .main
            ? Tokens.V1.Color.handleAccent
            : (isHovering ? Tokens.V1.Color.handleRule2 : Color.clear),
          in: Capsule()
        )
        .opacity(configuration.isPressed ? Tokens.V1.Feedback.pressedOpacity : 1)
        .contentShape(Capsule())
        .onHover { isHovering = $0 }
        .animation(
          reduceMotion ? nil : .easeOut(duration: Tokens.V1.Motion.fast), value: isHovering)
    }
  }
}

/// 面板根：带投影的透明边（与强提醒面板一致，无边框面板按内容自适应不会切掉投影）。
struct MeetingPromptPanelRoot: View {
  @ObservedObject var model: MeetingPromptViewModel
  @AppStorage(AppAppearance.defaultsKey) private var appearanceRawValue =
    AppAppearance.system.rawValue

  var body: some View {
    ZStack {
      if let sleepPrompt = model.sleepPrompt {
        SleepPausePromptCapsule(
          prompt: sleepPrompt, onEnd: model.onSleepEnd, onContinue: model.onSleepContinue
        )
        .padding(.horizontal, MeetingPresenceMetrics.strongShadowSide)
        .padding(.top, MeetingPresenceMetrics.strongShadowTop)
        .padding(.bottom, MeetingPresenceMetrics.strongShadowBottom)
      } else if let prompt = model.prompt {
        VStack(spacing: 6) {
          MeetingPromptCapsule(
            prompt: prompt, icon: model.icon, canExclude: model.canExclude,
            selectedProject: model.selectedProject, choosingProject: model.choosingProject,
            onProject: model.toggleProjects, selectedWindow: model.selectedWindow,
            onWindow: model.togglePicture, onStart: { model.start(prompt) },
            onIgnore: model.onIgnore, onNever: model.onNever,
            onEnd: model.onEnd, onContinue: model.onContinue, onDiscard: model.onDiscard,
            onScopeSwitch: model.onScopeSwitch, onScopeDismiss: model.onScopeDismiss
          )
          if case .start = prompt, model.choosingProject {
            PromptProjectList(model: model)
          } else if case .start(let info) = prompt, model.choosingWindow {
            PromptWindowList(model: model, matches: info.windows)
          }
        }
        .fixedSize()
        .padding(.horizontal, MeetingPresenceMetrics.strongShadowSide)
        .padding(.top, MeetingPresenceMetrics.strongShadowTop)
        .padding(.bottom, MeetingPresenceMetrics.strongShadowBottom)
      }
    }
    .preferredColorScheme(AppAppearance.persisted(appearanceRawValue).preferredColorScheme)
  }
}

@MainActor
final class MeetingPromptViewModel: ObservableObject {
  @Published var prompt: MeetingPrompt? {
    didSet {
      guard oldValue != prompt else { return }
      if case .start(let previous) = oldValue, case .start(let next) = prompt,
         previous.startedAt == next.startedAt, previous.app.key == next.app.key {
        // A title change must not discard the project or silently switch the selected window.
        if let selectedWindow, let prior = previous.windows.first(where: { $0.id == selectedWindow }),
           !next.windows.contains(where: {
             $0.id == prior.id && $0.pid == prior.pid && $0.bundle == prior.bundle && $0.title == prior.title
           }) { self.selectedWindow = nil }
        if next.windows.count < 2 { choosingWindow = false }
        return
      }
      closeProjects()
      choosingWindow = false
      selectedWindow = nil
      if case .start(let info) = prompt, info.windows.count == 1, autoPicture() {
        selectedWindow = info.windows[0].id
      }
      selectedProject = nil
      projects = nil
    }
  }
  @Published private(set) var choosingWindow = false
  @Published private(set) var selectedWindow: UInt32?
  var autoPicture: () -> Bool = { false }

  func togglePicture() {
    guard case .start(let info) = prompt, !info.windows.isEmpty else { return }
    closeProjects()
    if info.windows.count > 1 { choosingWindow.toggle() }
    else { selectedWindow = selectedWindow == nil ? info.windows.first?.id : nil }
  }

  func choosePicture(_ match: MeetingWindowEvidence?) {
    guard choosingWindow, case .start(let info) = prompt else { return }
    if let match, !info.windows.contains(match) { return }
    selectedWindow = match?.id
    choosingWindow = false
  }

  @Published private(set) var selectedProject: String?
  @Published private(set) var choosingProject = false
  @Published private(set) var projects: [String]?
  var loadProjects: @MainActor () async -> [String] = { [] }
  private var loading: Task<Void, Never>?

  func toggleProjects() {
    guard case .start = prompt else { return }
    choosingWindow = false
    if choosingProject { closeProjects(); return }
    choosingProject = true
    let load = loadProjects
    loading = Task { [weak self] in
      let names = await load()
      guard !Task.isCancelled, let self else { return }
      self.projects = names
    }
  }

  func choose(_ project: String?) {
    guard choosingProject, case .start = prompt else { return }
    if let project, projects?.contains(project) != true { return }
    selectedProject = project
    closeProjects()
  }

  private func closeProjects() {
    loading?.cancel()
    loading = nil
    choosingProject = false
  }

  func start(_ displayed: MeetingPrompt) {
    guard displayed == prompt, case .start(let info) = displayed else { return }
    let project = selectedProject
    choosingWindow = false
    closeProjects()
    onStart(info, project)
  }
  /// 暂停提问。非 nil 时胶囊只画它（排在最前）。
  @Published var sleepPrompt: PausePrompt?
  @Published var icon: NSImage?
  @Published var canExclude = true
  var onStart: (MeetingCallInfo, String?) -> Void = { _, _ in }
  var onIgnore: () -> Void = {}
  var onNever: () -> Void = {}
  var onEnd: () -> Void = {}
  var onContinue: () -> Void = {}
  var onDiscard: () -> Void = {}
  var onScopeSwitch: () -> Void = {}
  var onScopeDismiss: () -> Void = {}
  var onSleepEnd: () -> Void = {}
  var onSleepContinue: () -> Void = {}
}

extension MeetingPrompt {
  var quietText: String? {
    switch self {
    case .scopeSilent, .scopeIdle:
      return SystemAudioScopeNotice.sourceIdleText(appName: info.app.displayName)
    default: return nil
    }
  }

  fileprivate var scopeText: String {
    switch self {
    case .scopeFailed: return "系统声音可能没有录上"
    default: return "已改为录制全部系统声音"
    }
  }

  fileprivate var scopeLabelIdentifier: String {
    switch self {
    case .scopeSilent: return "meeting-prompt.scope-silent.label"
    case .scopeIdle: return "meeting-prompt.scope-idle.label"
    case .scopeFailed: return "meeting-prompt.scope-failed.label"
    default: return "meeting-prompt.scope-fallback.label"
    }
  }
}

/// Keep the reminder non-activating. Clicking a project never starts recording.
private struct PromptProjectList: View {
  @ObservedObject var model: MeetingPromptViewModel
  private typealias Palette = Tokens.V1.Color

  var body: some View {
    VStack(alignment: .leading, spacing: 6) {
      HStack {
        Text("本次记录的项目").font(.system(size: 13, weight: .semibold))
        Spacer()
        Button(action: model.toggleProjects) {
          Image(systemName: "xmark").frame(width: 22, height: 22).contentShape(Rectangle())
        }.buttonStyle(.plain).accessibilityLabel("收起项目列表")
      }.padding(.horizontal, 7)
      row(nil)
      Divider().overlay(Palette.handleRule2)
      ScrollView {
        LazyVStack(spacing: 3) {
          if let names = model.projects {
            if names.isEmpty {
              Text("暂无项目，可在会议库或词典中新建。")
                .font(Tokens.V1.Text.meta.font).padding(.vertical, 12)
            }
            ForEach(names, id: \.self) { row($0) }
          } else {
            ProgressView().controlSize(.small).padding(16)
          }
        }
      }.frame(height: 128)
    }
    .foregroundStyle(Palette.handleInk)
    .padding(10).frame(width: 320)
    .background(Palette.handle, in: RoundedRectangle(cornerRadius: 18))
    .overlay(RoundedRectangle(cornerRadius: 18).strokeBorder(Palette.handleRule))
    .tokenShadow(Tokens.V1.Shadow.floatNear)
    .runtimeAccessibilityIdentifier("meeting-prompt.projects")
  }

  private func row(_ project: String?) -> some View {
    let selected = project == model.selectedProject
    return Button { model.choose(project) } label: {
      HStack(spacing: 8) {
        Image(systemName: project == nil ? "globe" : "folder").frame(width: 16)
        Text(project ?? "不选项目 · 使用通用词典").lineLimit(1).truncationMode(.middle)
        Spacer(minLength: 4)
        if selected { Image(systemName: "checkmark") }
      }
      .font(Tokens.V1.Text.label.font)
      .foregroundStyle(selected ? Palette.handleAccent : Palette.handleInk)
      .padding(.horizontal, 9).frame(height: 29)
      .background(selected ? Palette.handleRule2 : Color.clear, in: RoundedRectangle(cornerRadius: 8))
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain).help(project ?? "使用通用词典")
    .accessibilityAddTraits(selected ? .isSelected : [])
  }
}

private struct PromptWindowList: View {
  @ObservedObject var model: MeetingPromptViewModel
  let matches: [MeetingWindowEvidence]
  private typealias Palette = Tokens.V1.Color

  var body: some View {
    VStack(alignment: .leading, spacing: 6) {
      HStack {
        Text("选择截屏窗口").font(.system(size: 13, weight: .semibold))
        Spacer()
        Button(action: model.togglePicture) {
          Image(systemName: "xmark").frame(width: 22, height: 22).contentShape(Rectangle())
        }.buttonStyle(.plain).accessibilityLabel("收起窗口列表")
      }.padding(.horizontal, 6)
      row(nil)
      Divider().overlay(Palette.handleRule2)
      ScrollView {
        LazyVStack(spacing: 3) { ForEach(matches) { row($0) } }
      }.frame(height: 128)
    }
    .foregroundStyle(Palette.handleInk)
    .padding(10).frame(width: 364)
    .background(Palette.handle, in: RoundedRectangle(cornerRadius: 18))
    .overlay(RoundedRectangle(cornerRadius: 18).strokeBorder(Palette.handleRule))
  }

  private func row(_ item: MeetingWindowEvidence?) -> some View {
    let selected = model.selectedWindow == item?.id
    return Button {
      model.choosePicture(item)
    } label: {
      HStack(spacing: 8) {
        Image(systemName: item == nil ? "waveform" : "camera")
        Text(item?.title ?? "只录声音，不截屏").lineLimit(1).truncationMode(.middle)
        Spacer()
        if let item {
          Text("\(Int(item.size.width))×\(Int(item.size.height))").font(.caption2).opacity(0.7)
        }
        if selected { Image(systemName: "checkmark") }
      }
      .font(Tokens.V1.Text.label.font)
      .foregroundStyle(selected ? Palette.handleAccent : Palette.handleInk)
      .padding(.horizontal, 9).frame(height: 29)
      .background(selected ? Palette.handleRule2 : .clear, in: RoundedRectangle(cornerRadius: 8))
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .help(item?.title ?? "只录声音，不截屏")
  }
}
