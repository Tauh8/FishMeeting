import AppKit
import FishMeetingCore
import SwiftUI

struct AssistantSetting: View {
  let title: String
  let detail: String
  @Binding var value: Bool

  var body: some View {
    HStack(spacing: 16) {
      VStack(alignment: .leading, spacing: 4) {
        Text(title).font(.system(size: 14, weight: .medium))
        Text(detail).font(.system(size: 12)).foregroundStyle(Tokens.V1.Color.ink3)
          .fixedSize(horizontal: false, vertical: true)
      }
      Spacer(minLength: 0)
      Toggle(title, isOn: $value).labelsHidden().toggleStyle(.v1Switch)
    }.padding(.horizontal, 16).padding(.vertical, 11)
  }
}

struct AssistantAlertSettings: View {
  @AppStorage(AssistantPreference.alert) private var mode = AssistantPreference.Mode.local.rawValue
  @AppStorage(AssistantPreference.privacy) private var hidden = false
  @AppStorage(MeetingQASettings.defaultsKey) private var enabled = true

  var body: some View {
    SettingsFormGroup("点名时的会议助手", hint: enabled
      ? "先提醒，再等对方说完。助手不会替你开麦。"
      : "在通用设置中打开会议助手后可用。") {
      HStack(spacing: 6) {
        ForEach(AssistantPreference.Mode.allCases, id: \.rawValue) { option in
          Button { mode = option.rawValue } label: {
            Text(option.rawValue).padding(.vertical, 8).frame(maxWidth: .infinity)
              .background(mode == option.rawValue ? Color.accentColor.opacity(0.13) : .clear, in: .rect(cornerRadius: 9))
              .foregroundStyle(mode == option.rawValue ? Color.accentColor : .secondary)
          }.buttonStyle(.plain)
        }
      }.padding(10).disabled(!enabled)
      Text("选择背景或建议后，点名时会把最近 90 秒的转写交给助手模型，可能产生费用。")
        .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 16).padding(.bottom, 10)
      Divider()
      AssistantSetting(title: "隐私模式", detail: "保留点名提醒，隐藏建议并暂停自动分析。", value: $hidden)
    }
  }
}

struct AssistantCallCard: View {
  @ObservedObject var runtime: AssistantRuntime
  var floating = false
  @AppStorage(AssistantPreference.privacy) private var hidden = false
  var body: some View {
    if let call = runtime.call, !hidden {
      VStack(alignment: .leading, spacing: 7) {
        HStack {
          Label(call.direct ? "可能在问你" : "有人提到你", systemImage: "bell.badge.fill")
            .foregroundStyle(Color.accentColor).font(.headline)
          Spacer()
          if runtime.checking { ProgressView().controlSize(.small) }
          Button("知道了") { runtime.dismissCall() }
        }
        Text(call.text).lineLimit(2).foregroundStyle(.secondary).font(.callout)
        if !runtime.suggestion.isEmpty {
          Text(runtime.suggestion).textSelection(.enabled).lineLimit(floating ? 5 : 4)
            .help(runtime.suggestion)
        }
        HStack(spacing: 14) {
          if runtime.session?.supportsLiveReplay == true {
            Button { runtime.session?.replayPhrase(call.phrase) } label: {
              Label(MeetingQATimeLabel.format(call.phrase.t0), systemImage: "play.circle")
            }
          }
          Button("继续追问") { runtime.followUp(event: call.event) }
          if call.direct {
            Button("帮我简短回答") {
              runtime.followUp(event: call.event, draft: "结合这段问题，给我一句简短的口头回答，不能确定的请标出来。")
            }
          }
        }.foregroundStyle(Color.accentColor)
      }.font(.system(size: 12)).buttonStyle(.plain).padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(.regularMaterial, in: .rect(cornerRadius: 15))
        .overlay(RoundedRectangle(cornerRadius: 15).stroke(Color.accentColor.opacity(0.25)))
        .padding(8)
    }
  }
}

struct AssistantReviewCard: View {
  @ObservedObject var runtime: AssistantRuntime
  let jump: (Double) -> Void
  @AppStorage(AssistantPreference.privacy) private var hidden = false
  var body: some View {
    if !hidden, runtime.call == nil {
      if let result = runtime.review {
        VStack(alignment: .leading, spacing: 6) {
          Text(result.body).font(.callout).lineLimit(4)
          HStack {
            ForEach(result.sources, id: \.self) { source in
              if case .thisMeeting(let time) = source {
                Button(MeetingQATimeLabel.format(time)) { jump(time) }
              }
            }
            Spacer()
            Button("追问") {
              if let dir = runtime.session?.currentMeetingDirectory,
                let time = result.sources.compactMap({ if case .thisMeeting(let t) = $0 { t } else { nil } }).last {
                runtime.focus(time: time, question: "核对这条提示，列出依据和建议的下一步。\n\(result.body)", directory: dir)
                runtime.clearReview()
              }
            }
            Button("忽略") { runtime.clearReview() }
          }.font(.caption).foregroundStyle(Color.accentColor).buttonStyle(.plain)
        }.padding(12).background(.orange.opacity(0.08), in: .rect(cornerRadius: 12)).padding(8)
      } else if !runtime.reviewError.isEmpty {
        Button("主动检查暂不可用 · 查看模型设置") { runtime.coordinator?.showSettings(section: .providers) }
          .buttonStyle(.plain).font(.caption).padding(8)
      }
    }
  }
}

struct AssistantTools: View {
  @ObservedObject var controller: MeetingQAController
  let host: MeetingQAHost
  @State private var showScope = false
  @State private var showSlides = false
  @State private var slides: [AssistantSlide] = []
  @AppStorage(MeetingQASettings.webSearchDefaultsKey) private var web = false
  @AppStorage(AssistantPreference.privacy) private var hidden = false
  @AppStorage(AssistantPreference.memory) private var memory = false

  var body: some View {
    HStack(spacing: 10) {
      HStack(spacing: 2) {
        ForEach(AssistantMode.allCases, id: \.self) { mode in
          Button { controller.mode = mode } label: {
            Text(mode.rawValue).padding(.horizontal, 6).padding(.vertical, 4)
              .foregroundStyle(controller.mode == mode ? Color.accentColor : .secondary)
              .background(controller.mode == mode ? Color.accentColor.opacity(0.12) : .clear, in: Capsule())
          }
        }
      }
      Spacer(minLength: 0)
      ReminderMenu(tool: controller.runtime.reminders, controller: controller, directory: host.meetingDirectory)
      Button { showSlides.toggle() } label: { Image(systemName: "photo.on.rectangle") }
        .help("选择一张会议截图，仅随本次提问发送")
        .popover(isPresented: $showSlides) { gallery }
      Button { showScope.toggle() } label: {
        Image(systemName: "slider.horizontal.3").accessibilityLabel("助手可用的资料")
      }.popover(isPresented: $showScope) {
        VStack(alignment: .leading, spacing: 12) {
          Text("助手可用的资料").font(.headline)
          Toggle("同项目最近 3 场纪要", isOn: $controller.project)
          if controller.project && !controller.hasPastMinutes {
            Text("未找到可用的往期纪要").font(.caption).foregroundStyle(.secondary)
          }
          Toggle("使用通用设置里的个人记忆", isOn: $memory)
          Toggle("明确要求搜索时允许联网", isOn: $web)
          Divider()
          Toggle("隐私模式 · 暂停自动分析和 AI 事件判断", isOn: $hidden)
          Button("配置助手模型") { showScope = false; AssistantRuntime.shared.coordinator?.showSettings(section: .providers) }
        }.toggleStyle(.switch).frame(width: 280).padding(18)
      }
    }.font(.system(size: 12)).buttonStyle(.plain)
    if let slide = controller.slide {
      HStack {
        Label("随这一问发送截图 · \(slide.label)", systemImage: "photo")
        Spacer()
        Button("移除") { controller.slide = nil }
      }.font(.caption)
    }
    if let background = controller.followUpHint, !hidden {
      Text(background).font(.caption).foregroundStyle(.secondary).lineLimit(2).help(background)
    }
    if let quote = controller.quotedPassage {
      HStack(alignment: .top) {
        Image(systemName: "text.quote").foregroundStyle(Color.accentColor)
        Text(quote).lineLimit(3).frame(maxWidth: .infinity, alignment: .leading)
        Button { controller.quotedPassage = nil; controller.focusTime = nil } label: {
          Image(systemName: "xmark.circle.fill")
        }.buttonStyle(.plain).help("移除引用").accessibilityLabel("移除引用")
      }.font(.callout).padding(10).background(Color.accentColor.opacity(0.06), in: RoundedRectangle(cornerRadius: 8))
    } else if let focus = controller.focusTime {
      HStack {
        Label("围绕 \(MeetingQATimeLabel.format(focus)) 的发言", systemImage: "quote.bubble")
        Spacer()
        Button("取消") { controller.focusTime = nil; controller.followUpHint = nil }
      }.font(.caption)
    }
  }

  private var gallery: some View {
    VStack(alignment: .leading, spacing: 10) {
      Text("选择会议截图").font(.headline)
      Text("仅发送所选画面，需配置支持图片的助手模型。").font(.caption).foregroundStyle(.secondary)
      if slides.isEmpty { Text("暂无可用截图").padding() }
      else {
        ScrollView {
          LazyVGrid(columns: [GridItem(.adaptive(minimum: 134))]) {
            ForEach(slides) { slide in
              Button { controller.slide = slide; showSlides = false } label: {
                VStack {
                  AsyncImage(url: slide.url) { image in image.resizable().scaledToFit() } placeholder: { Color.gray.opacity(0.1) }
                    .frame(height: 82).clipShape(.rect(cornerRadius: 7))
                  Text(slide.label).font(.caption.monospacedDigit())
                }
              }.buttonStyle(.plain)
            }
          }
        }.frame(height: 236)
      }
    }.frame(width: 330).padding(16).task {
      guard let directory = host.meetingDirectory else { return }
      slides = await Task.detached { Array(AssistantSlide.list(directory).reversed()) }.value
    }
  }
}

struct AssistantActions: View {
  let answer: MeetingQAAnswer
  let turn: MeetingQATurn
  let directory: URL?
  let retry: () -> Void
  @State private var confirm = false
  @State private var todo = false
  @State private var text = ""
  @State private var status = ""
  @State private var saving = false

  private var anchor: Double {
    for case .thisMeeting(let t) in answer.sources { return t }
    return turn.askedAt
  }

  var body: some View {
    VStack(alignment: .leading, spacing: 5) {
      HStack(spacing: 13) {
        Button("复制") {
          NSPasteboard.general.clearContents()
          NSPasteboard.general.setString(answer.body, forType: .string)
          status = "已复制"
        }
        Button("存为笔记") { edit(asTodo: false) }
        Button("建待办") { edit(asTodo: true) }
        Button(turn.slide == nil ? "重新回答" : "不附图重答", action: retry)
      }.font(.caption).buttonStyle(.plain).foregroundStyle(.secondary).disabled(saving)
      if !status.isEmpty { Text(status).font(.caption).foregroundStyle(.secondary) }
    }
    .popover(isPresented: $confirm) {
      VStack(alignment: .leading, spacing: 12) {
        Text(todo ? "添加到待办" : "保存到补充记录").font(.headline)
        TextField(todo ? "待办标题" : "笔记内容", text: $text, axis: .vertical)
          .lineLimit(2...8).textFieldStyle(.roundedBorder)
        HStack {
          Text(MeetingQATimeLabel.format(anchor)).font(.caption.monospacedDigit())
          Spacer()
          Button("取消") { confirm = false }
          Button("保存") { save() }.keyboardShortcut(.defaultAction)
            .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || saving)
        }
      }.padding(16).frame(width: 330)
    }
  }

  private func edit(asTodo: Bool) {
    todo = asTodo
    text = asTodo ? String(answer.body.prefix(64)) : answer.body
    confirm = true
  }

  private func save() {
    guard let directory else { return }
    let paths = MeetingPaths(directory: directory)
    let value = text.components(separatedBy: .newlines).joined(separator: " ")
    confirm = false
    saving = true
    Task {
      defer { saving = false }
      do {
        let runtime = AssistantRuntime.shared
        let metadata = try MeetingStore().read(from: paths)
        if todo {
          guard let page = runtime.coordinator?.todoPage else { throw MeetingQAServiceError.unavailable }
          let draft = TodoDraft(title: value, note: "\(metadata.title) · \(MeetingQATimeLabel.format(anchor))\n\(answer.body)",
            project: metadata.project, meetingID: metadata.id,
            source: TodoSource(meetingID: metadata.id, meetingTitle: metadata.title,
              meetingStartedAt: metadata.startedAt, project: metadata.project,
              candidateText: value, evidence: turn.question,
              anchor: TranscriptAnchor(seconds: anchor).timecode, addedAt: Date()))
          _ = try page.store.add([draft], expectedRevision: page.store.load().state.revision, now: Date())
          page.reloadSynchronously()
        } else if runtime.session?.currentMeetingDirectory == directory {
          guard runtime.notes?.addNote(value, elapsedOverride: anchor) == true else { throw MeetingQAServiceError.unavailable }
        } else {
          let writer = try NotesWriter(fileURL: paths.notes)
          try await writer.append(elapsed: anchor, text: value, suffix: "会议助手")
          NotificationCenter.default.post(name: .assistantNoteAdded, object: directory)
        }
        status = todo ? "已添加到待办" : "已添加到补充记录"
      } catch { status = "保存失败，\(error.localizedDescription)" }
    }
  }
}
