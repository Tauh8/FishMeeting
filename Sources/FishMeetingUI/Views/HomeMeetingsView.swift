import AppKit
import FishMeetingCore
import SwiftUI

struct HomeMeetingsView: View {
  @ObservedObject var model: MeetingLibraryModel
  @ObservedObject var coordinator: AppCoordinator
  @Environment(\.minutesUsesChatGPTPlan) private var minutesUsesChatGPTPlan
  @Environment(\.postMeetingTranscriptionSettings) private var transcriptionSettings
  @State private var filter = HomeMeetingFilter.all
  @State private var renameTarget: MeetingLibraryItem?
  @State private var renamedTitle = ""
  @State private var importedDirectory: URL?

  private var meetings: [MeetingLibraryItem] { model.meetings.filter { $0.status != .recording } }

  /// 首页是**待办面板**,回答「我最近在忙什么、有什么没收尾」;
  /// 会议库是**检索面板**,回答「我要找某一场会」。
  /// 2026-09-20 owner:两页原来都显示全部会议,底部那句「在会议库里看全部 N 场」
  /// 因此是假的——点进去看到的是同一批,只是多了筛选与分组。首页截断到最近若干场,
  /// 那句话才成立,两页的职责也才分得开。
  nonisolated static let recentLimit = 8

  private var matching: [MeetingLibraryItem] {
    let hits = Set(model.librarySearchResults.map(\.meetingID))
    return meetings.filter {
      filter.matches(model.pipelineState(for: $0))
        && (model.librarySearchQuery.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
          || hits.contains($0.id))
    }
  }

  /// 只有「近 8 场」这一档截断。待办三档不截断(owner 2026-09-20):
  /// 「没做纪要 1」若那一场在三个月前,截断会把它藏起来——而那正是最需要看见的。
  /// 这样每个页签的数字都等于你能看到的行数。
  private var items: [MeetingLibraryItem] {
    filter == .all ? Array(matching.prefix(Self.recentLimit)) : matching
  }

  var body: some View {
    VStack(alignment: .leading, spacing: Tokens.V1.Space.sm) {
      // 标题、筛选和会议库入口保持同一行。
      HStack(spacing: Tokens.V1.Space.lg) {
        Text(model.librarySearchQuery.isEmpty ? "最近会议" : "搜索结果").font(Tokens.V1.Text.title.font)
        HStack(spacing: 4) {
        ForEach(HomeMeetingFilter.allCases, id: \.self) { candidate in
          let selected = filter == candidate
          Button {
            HangSentinel.shared.note("home:filter:\(candidate.rawValue)")
            filter = candidate
          } label: {
            HStack(alignment: .firstTextBaseline, spacing: Tokens.V1.Space.s2xs) {
              Text(candidate.title)
              if candidate != .all {
                let count = meetings.filter { candidate.matches(model.pipelineState(for: $0)) }.count
                Text("\(count)")
                  .font(Tokens.V1.Text.meta.font)
                  .foregroundStyle(Tokens.V1.Color.ink3)
                  // 数字进标识:后台检查读不到文字,靠它核对页签计数。
                  .runtimeAccessibilityIdentifier("home.filter.\(candidate.rawValue).count-\(count)")
              }
            }
            .font(selected ? Tokens.V1.Text.strong.font : Tokens.V1.Text.label.font)
            .foregroundStyle(selected ? Tokens.V1.Color.accent : Tokens.V1.Color.ink3)
            .padding(.horizontal, 12).frame(height: 30)
            .background(selected ? Tokens.V1.Color.accentSoft : .clear, in: Capsule())
            .contentShape(Capsule())
          }
          .buttonStyle(.plain)
          .accessibilityAddTraits(selected ? .isSelected : [])
          .runtimeAccessibilityIdentifier("home.filter.\(candidate.rawValue)")
        }
        }
        Spacer(minLength: 0)
        // 去会议库的链接挪到这一行的右端,底下那句「在会议库里看全部 N 场」随之删掉——同一件事
        // 一处说。一场都没有时不画:空状态已经说了「还没有会议记录」。
        if !meetings.isEmpty {
          Button { coordinator.openLibrary() } label: {
            HStack(spacing: Tokens.V1.Space.s3xs) {
              Text("全部会议 (\(meetings.count))")
              Image(systemName: "chevron.right").imageScale(.small)
            }
            .font(Tokens.V1.Text.label.font)
            .foregroundStyle(Tokens.V1.Color.accent)
            .contentShape(Rectangle())
          }
          .buttonStyle(.plain)
          .help("首页只列最近 \(Self.recentLimit) 场")
        }
      }
      // 分隔线单独占一行，沿用 VStack 的上下间距，避免贴住选中胶囊。
      Rectangle().fill(Tokens.V1.Color.rule)
        .frame(height: Tokens.V1.Size.controlRuleWidth)
        .accessibilityHidden(true)
      // 已有列表时后台重扫不打转:列表先照旧显示,扫完就地换成新的。只有冷启动、
      // 手里一场都没有的时候才转圈。
      if (model.isReloading && model.meetings.isEmpty) || model.isLibrarySearching {
        ProgressView().controlSize(.small)
      }
      if let error = model.importError { homeError(error) }
      if let directory = importedDirectory, let item = model.libraryItem(atDirectory: directory) {
        HStack {
          Label("已导入「\(item.title)」", systemImage: "checkmark.circle.fill")
            .lineLimit(1)
          Spacer()
          Button("查看转写") {
            coordinator.openLibrary(focus: directory, opensTranscript: true)
          }.buttonStyle(.v1Outline)
          Button { importedDirectory = nil } label: { Image(systemName: "xmark") }
            .buttonStyle(.plain).accessibilityLabel("关闭导入提示")
        }.padding(.vertical, Tokens.V1.Space.xs)
      }
      if let error = model.deletionError ?? model.titleError ?? model.exportError {
        homeError(error)
      }
      if let notice = model.exportNotice { Text(notice).font(Tokens.V1.Text.meta.font) }
      if items.isEmpty, !model.isReloading, !model.isLibrarySearching {
        Text(meetings.isEmpty ? "还没有会议记录" : "没有符合条件的会议")
          .font(Tokens.V1.Text.body.font).foregroundStyle(Tokens.V1.Color.ink3)
          .padding(.vertical, Tokens.V1.Space.lg)
      }
      LazyVStack(spacing: 0) {
        ForEach(items) { item in
          row(item)
            .overlay(alignment: .bottom) {
              if item.id != items.last?.id {
                Rectangle().fill(Tokens.V1.Color.rule).frame(height: Tokens.V1.Size.controlRuleWidth)
              }
            }
        }
      }
    }
    .padding(.horizontal, 22).padding(.vertical, 16)
    .background(Tokens.V1.Color.raised, in: FishStyle.panel)
    .overlay(FishStyle.panel.strokeBorder(Tokens.V1.Color.rule.opacity(0.88), lineWidth: 0.75))
    .runtimeAccessibilityIdentifier("home.meetings")
    .confirmationDialog(
      "删除会议？",
      isPresented: Binding(
        get: { model.pendingDeletion != nil }, set: { if !$0 { model.pendingDeletion = nil } }),
      titleVisibility: .visible, presenting: model.pendingDeletion
    ) { item in
      Button("删除「\(item.title)」", role: .destructive) {
        Task { await model.confirmDeletion(of: item) {} }
      }
      Button("取消", role: .cancel) {}
    } message: { _ in
      Text("这场会议的录音、转写、补充记录和纪要会一并永久删除，无法恢复。已加入的待办与来源摘录会保留。")
        .runtimeAccessibilityIdentifier("meeting.delete.keeps-todos")
    }
    .modifier(TranscriptionConfirmationDialog(model: model, detailed: false))
    .onReceive(coordinator.postMeetingTasks.changes) { event in
      if case .imported(let directory) = event { importedDirectory = directory }
      if model.isImporting { importedDirectory = nil }
    }
    .onChange(of: transcriptionSettings, initial: true) { _, settings in
      model.transcriptionSettings = settings
    }
    .confirmationDialog(
      "生成纪要",
      isPresented: Binding(
        get: { model.pendingMinutesGeneration != nil },
        set: { if !$0 { model.pendingMinutesGeneration = nil } }),
      titleVisibility: .visible, presenting: model.pendingMinutesGeneration
    ) { item in
      Button(MinutesGenerationScope.chineseOnly.actionTitle(usesChatGPTPlan: minutesUsesChatGPTPlan)) {
        model.generateMinutes(for: item, scope: .chineseOnly)
      }
      Button(MinutesGenerationScope.bilingual.actionTitle(usesChatGPTPlan: minutesUsesChatGPTPlan)) {
        model.generateMinutes(for: item, scope: .bilingual)
      }
      Button("取消", role: .cancel) {}
    } message: { _ in
      Text("一种语言一次模型调用。只使用已保存的转写、笔记和画面文字，不上传录音。")
    }
    .alert(
      "重命名会议",
      isPresented: Binding(
        get: { renameTarget != nil }, set: { if !$0 { renameTarget = nil } }),
      presenting: renameTarget
    ) { item in
      TextField("会议名称", text: $renamedTitle)
      Button("保存") { _ = model.rename(item, to: renamedTitle) }
      Button("取消", role: .cancel) {}
    }
  }

  private func homeError(_ text: String) -> some View {
    Text(text).font(Tokens.V1.Text.meta.font).foregroundStyle(Tokens.V1.Color.warn)
  }

  private func row(_ item: MeetingLibraryItem) -> some View {
    let state = model.pipelineState(for: item)
    let transcription = model.transcriptionActions(for: item).primary
    return HStack(spacing: Tokens.V1.Space.sm) {
      Button {
        open(item)
      } label: {
        HStack(spacing: 12) {
          Image(systemName: item.isImportedRecording ? "waveform.badge.plus" : "waveform")
            .font(.system(size: 15, weight: .medium))
            .foregroundStyle(item.isImportedRecording ? Tokens.V1.Color.iris : Tokens.V1.Color.accent)
            .frame(width: 32, height: 32)
            .background(item.isImportedRecording ? Tokens.V1.Color.mist : Tokens.V1.Color.paper2,
                        in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            .accessibilityHidden(true)
          Text(item.title).font(.system(size: 14, weight: .medium)).lineLimit(1)
          if let project = item.project, !project.isEmpty {
            Text(project)
              .font(.system(size: Tokens.V1.Text.micro.size))
              .foregroundStyle(Tokens.V1.Color.ink2)
              .lineLimit(1)
              .padding(.horizontal, Tokens.V1.Space.s2xs)
              .padding(.vertical, Tokens.V1.Space.s3xs / 2)
              .overlay(
                RoundedRectangle(cornerRadius: Tokens.V1.Radius.xs)
                  .strokeBorder(Tokens.V1.Color.controlRule, lineWidth: Tokens.V1.Size.controlRuleWidth)
              )
              .layoutPriority(-1)
          }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
      }.buttonStyle(.plain)
      // 时间是这一行第二要紧的信息,用 12 号等宽(会议库更密,仍是 11 号 timecode)。
      Text(ChineseDateText.dayAndTime(item.startedAt))
        .font(Tokens.V1.Text.meta.font).monospacedDigit()
        .foregroundStyle(Tokens.V1.Color.ink3).lineLimit(1)
        .frame(width: Tokens.V1.Size.homeColTime, alignment: .trailing)
      // 与会议库共用同一枚结论胶囊,同一件事不再两个页面两套判定。
      MeetingOutcomePill(MeetingOutcomePill.outcome(for: state))
      .frame(width: Tokens.V1.Size.homeColState, alignment: .leading)
      Group {
        if state.nextAction != .none || state.hasFormalMinutes || transcription != nil
          || state.transcription == .inProgress || state.minutes == .inProgress
        {
          let title = nextTitle(state, transcription: transcription)
          let enabled = nextEnabled(item, state: state, transcription: transcription)
          Button(title) { next(item, state: state, transcription: transcription) }
            .buttonStyle(V1ButtonStyle.v1Outline.height(Tokens.V1.Size.controlSm))
            .disabled(!enabled)
            .help(transcription?.block?.text ?? model.minutesBlockedReason(for: item) ?? "")
            // 按钮名和可用态进标识:后台检查读不到文字,靠它核对缺口没有把真实下一步盖掉
            // (PR #381 评审:把「去确认」加回首页时没有检查变红)。
            .runtimeAccessibilityIdentifier(
              "home.meeting.\(item.id).next.\(title).\(enabled ? "on" : "off")")
        } else {
          Color.clear
        }
      }
      .frame(width: Tokens.V1.Size.homeColAction)
    }
    .padding(.horizontal, Tokens.V1.Space.xs)
    .frame(height: Tokens.V1.Size.rowHome)
    .background(HomeRowHover())
    // 行尾原来常驻一枚「⋯」(owner 2026-09-21:「这个点有啥用呢?也没啥用啊」)。
    // 里面的重命名 / 删除 / 导出不是没用,是不该占一整列常驻:收进右键菜单——Mac 上
    // 对某一行的次要操作本来就在右键里,需要时在,不需要时不占地方。
    .contextMenu {
      Button("重命名") {
        renamedTitle = item.title
        renameTarget = item
      }
      Button("导出") { export(item) }.disabled(!model.canExport(item))
      Divider()
      Button("删除", role: .destructive) { model.pendingDeletion = item }
        .disabled(!model.isDeletable(item))
    }
    .runtimeAccessibilityIdentifier("home.meeting.\(item.id)")
  }

  /// 进行中、已有正式纪要时都是「查看」;转写这一步没完成时由单场投影给名字(票 07)。
  private func nextEnabled(
    _ item: MeetingLibraryItem, state: MeetingPipelineState, transcription: TranscriptionActionOption?
  ) -> Bool {
    if isViewing(state) { return true }
    if let transcription { return model.canStart(transcription, for: item) }
    return state.nextAction == .none || model.canGenerateMinutes(for: item)
  }

  private func isViewing(_ state: MeetingPipelineState) -> Bool {
    state.transcription == .inProgress || state.minutes == .inProgress || state.hasFormalMinutes
  }

  private func nextTitle(_ state: MeetingPipelineState, transcription: TranscriptionActionOption?) -> String {
    if state.transcription == .inProgress || state.minutes == .inProgress { return "查看进度" }
    // 点进去是这场会的详情,里面不止纪要:一页纸、纪要、完整转写、会中记录都在。
    // 所以叫「查看详情」,不叫「查看纪要」。下面 .none 那支走的是同一个 open(item),
    // 原来叫「查看会议」,同一个动作不留两个名字。
    if state.hasFormalMinutes { return "查看详情" }
    if let transcription { return transcription.action.primaryTitle }
    switch state.nextAction {
    case .generateMinutes, .regenerateMinutes: return "生成纪要"
    case .retryTranscription, .none: return "查看详情"
    }
  }

  private func next(
    _ item: MeetingLibraryItem, state: MeetingPipelineState, transcription: TranscriptionActionOption?
  ) {
    HangSentinel.shared.note("home:next:\(transcription?.action.rawValue ?? state.nextAction.rawValue)")
    if isViewing(state) {
      open(item)
    } else if let transcription {
      model.request(transcription, for: item)
    } else if state.nextAction == .generateMinutes || state.nextAction == .regenerateMinutes {
      if model.canGenerateMinutes(for: item) { model.pendingMinutesGeneration = item }
    } else {
      open(item)
    }
  }

  private func open(_ item: MeetingLibraryItem) {
    coordinator.openLibrary(focus: item.paths.directory)
    coordinator.librarySelectedTab = item.hasFormalMinutes ? .minutes : .onePage
  }

  private func export(_ item: MeetingLibraryItem) {
    let panel = NSOpenPanel()
    panel.canChooseFiles = false
    panel.canChooseDirectories = true
    panel.canCreateDirectories = true
    panel.prompt = "导出"
    guard panel.runModal() == .OK, let url = panel.url else { return }
    model.exportMeetingPackage(for: item, to: url)
  }
}

enum HomeMeetingFilter: String, CaseIterable {
  // 「完备度缺」(票 04 第一轮改名「有缺口」)2026-12-09 去掉:缺口不露在外层(capture-source-exit 票 04 第二轮)。
  case all, transcription, minutes
  var title: String {
    switch self {
    case .all: return "近 \(HomeMeetingsView.recentLimit) 场"
    // 措辞与会议库的 LibraryQueueFilter 对齐。后两档谓词完全相同,直接用同一个词;
    // 第一档在首页是「待转写 + 转写失败」的并集(没做过的也该出现在待办里),
    // 所以叫「转写未完成」(M4),而不是会议库那档只管失败的「转写失败」。
    case .transcription: return "转写未完成"
    case .minutes: return "待纪要"
    }
  }
  func matches(_ state: MeetingPipelineState) -> Bool {
    switch self {
    case .all: return true
    case .transcription: return state.transcription == .notStarted || state.transcription == .failed
    case .minutes: return LibraryQueueFilter.awaitingMinutes.matches(state)
    }
  }
}

private struct HomeRowHover: View {
  @State private var hovered = false
  var body: some View {
    RoundedRectangle(cornerRadius: Tokens.V1.Radius.sm)
      .fill(hovered ? Tokens.V1.Color.paper2 : .clear)
      .onHover { hovered = $0 }
  }
}
