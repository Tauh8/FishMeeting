import AppKit
import FishMeetingCore
import SwiftUI
import UniformTypeIdentifiers

struct HomeView<Notices: View>: View {
  @ObservedObject var coordinator: AppCoordinator
  @ObservedObject var tagDirectory: ClientProjectDirectory
  @ObservedObject var session: RecordingSession
  @ObservedObject var preferences: NameAlertPreferencesStore
  @StateObject var model: MeetingLibraryModel
  @Binding var title: String
  @Binding var client: String
  @Binding var project: String
  @Binding var language: MeetingLanguage
  @ObservedObject var modelManager: LocalModelAssetManager
  @SpeechPreferences private var liveOptions: DoubaoLiveOptions
  let usesDoubao: Bool
  let preparationVisible: Bool
  let capabilityID: String?
  @State private var dropTargeted = false
  @FocusState private var searchFocused: Bool
  @Environment(\.colorScheme) private var colorScheme
  /// 进首页那一刻会是不是已经在录。只有「开着会、专门回来看一眼首页」才画录制态;
  /// 在首页上点开始记录的那一下,相位变成录制、驾驶舱马上接管,中间不该闪一下录制卡。
  /// 在 init 里取值而不是 onAppear:onAppear 在第一帧之后才跑,会先闪一帧闲时表单。
  @State private var arrivedDuringMeeting: Bool
  /// 正在废弃这一场:会已经不存在了,卡上不该再画它(废弃是先回首页、后台再删)。
  let discarding: Bool
  let notices: Notices
  let onStart: () -> Void

  init(
    coordinator: AppCoordinator, session: RecordingSession,
    dictionaryStore: DictionaryStore,
    title: Binding<String>, client: Binding<String>, project: Binding<String>,
    language: Binding<MeetingLanguage>,
    modelManager: LocalModelAssetManager, preparationVisible: Bool, capabilityID: String?,
    usesDoubao: Bool = false, discarding: Bool = false,
    onStart: @escaping () -> Void,
    @ViewBuilder notices: () -> Notices
  ) {
    self.coordinator = coordinator
    tagDirectory = coordinator.todoPage.tagDirectory
    self.session = session
    preferences = coordinator.nameAlertPreferences
    _title = title
    _client = client
    _project = project
    _language = language
    self.notices = notices()
    self.onStart = onStart
    self.usesDoubao = usesDoubao
    self.discarding = discarding
    _arrivedDuringMeeting = State(initialValue: session.phase == .recording)
    self.modelManager = modelManager
    self.preparationVisible = preparationVisible
    self.capabilityID = capabilityID
    // 首页的「最近的会」和会议库共用上一次扫盘的列表:先画出来,后台照常重扫。
    _model = StateObject(
      wrappedValue: {
        let model = MeetingLibraryModel(
          meetingStore: coordinator.meetingStore, focus: nil, recordingSession: session,
          postMeetingTasks: coordinator.postMeetingTasks,
          dictionaryStore: dictionaryStore,
          initialMeetings: coordinator.libraryItemsCache)
        model.onSnapshotApplied = { [weak coordinator] items in
          coordinator?.libraryItemsCache = items
        }
        return model
      }())
  }

  var body: some View {
    VStack(spacing: 0) {
      WorkspaceTopBar("首页", detail: ChineseDateText.dayWithWeekday()) {
        searchField.frame(width: 312)
      }
        .runtimeAccessibilityIdentifier("home.top-bar")
        .onAppear { coordinator.todoPage.reloadSynchronously() }
      notices
      ScrollView {
        VStack(alignment: .leading, spacing: Tokens.V1.Space.lg) {
          entryCard
          HomeMeetingsView(model: model, coordinator: coordinator)
        }
        .frame(maxWidth: Tokens.V1.Size.homeContentMax)
        .padding(.horizontal, Tokens.V1.Space.xl)
        .padding(.vertical, Tokens.V1.Space.lg)
        .frame(maxWidth: .infinity)
      }
    }
    .foregroundStyle(Tokens.V1.Color.ink)
    .background(Tokens.V1.Color.paper)
    .runtimeAccessibilityIdentifier("home")
    .onAppear { model.reload() }
    .onDisappear { model.cancelViewScopedWork() }
    .sheet(item: $model.pendingImportSheet) { sheet in
      ImportRecordingForm(model: model, sheet: sheet, initialProject: project)
    }
  }

  // MARK: - 入口

  var entryCard: some View {
    EntryCardsLayout(spacing: Tokens.V1.Space.lg) {
      startCard
      findCard
    }
    .background(HomeEntryArtwork())
    .clipShape(FishStyle.panel)
    .contentShape(FishStyle.panel)
    .overlay(FishStyle.panel.strokeBorder(
      dropTargeted ? Tokens.V1.Color.accent : Tokens.V1.Color.rule.opacity(0.85),
      lineWidth: dropTargeted ? 2 : 0.75))
    .shadow(color: FishStyle.shadow.opacity(0.07), radius: 20, y: 7)
    .dropDestination(for: URL.self) { urls, _ in
      guard !model.isImporting, urls.count == 1, let url = urls.first, url.isFileURL else { return false }
      model.beginImport(sourceFileURL: url)
      return true
    } isTargeted: { dropTargeted = $0 }
    .runtimeAccessibilityIdentifier("home.entry")
  }

  /// Meeting controls stay in the same location when the live session replaces the form.
  private var startCard: some View {
    VStack(alignment: .leading, spacing: 0) {
      // 录制态中间那块「此刻」要吃掉多余的高度,优先级高过下面的 Spacer。
      if isRecording { recordingColumn.layoutPriority(1) } else { formColumn }
      // Spacer 单独算一格时 VStack 会在它两边各加一次间距,表单和按钮之间凭空多出 16。
      Spacer(minLength: 12)
      if !isRecording && (preparationVisible || usesDoubao) {
        Button {
          coordinator.showSettings(section: .providers)
        } label: {
          Label(usesDoubao ? (session.microphoneRequested ? "豆包 2.0 · \(liveOptions.delay.rawValue)   电脑声音和麦克风音频将发送至火山引擎" : "豆包 2.0 · \(liveOptions.delay.rawValue)   仅电脑声音发送至火山引擎") : "配置豆包实时转写，无需下载本地模型",
                systemImage: "checkmark.shield")
            .font(Tokens.V1.Text.meta.font)
        }
        .buttonStyle(.textAction)
        .padding(.bottom, Tokens.V1.Space.xs)
        .runtimeAccessibilityIdentifier("home.doubao-settings")
      }
      primaryAction
    }
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    .padding(.leading, 28).padding(.trailing, 8).padding(.vertical, 23)
    .runtimeAccessibilityIdentifier("home.start-card", tracksHitRegion: true)
  }

  private var findCard: some View {
    VStack(spacing: 6) {
      HomeFish()
      VStack(spacing: 0) {
        if model.isImporting {
          RecordingImportProgress(model: model).padding(16)
        } else {
          Button(action: pickImportFile) {
            FishQuickAction(symbol: "arrow.up.doc", title: "导入录音",
                            detail: dropTargeted ? "松开以选择文件" : "选择或拖入音频、视频文件",
                            tint: Tokens.V1.Color.accent)
          }
          .buttonStyle(FishActionStyle())
          .runtimeAccessibilityIdentifier("home.import-recording")
        }
        Divider().padding(.leading, 66).padding(.trailing, 17)
        MeetingPictureButton(session: session, inHome: true)
      }
      .background(.ultraThinMaterial)
      .background(Tokens.V1.Color.raised.opacity(0.82))
      .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
      .overlay(RoundedRectangle(cornerRadius: 20, style: .continuous)
        .strokeBorder(Tokens.V1.Color.raised.opacity(0.85), lineWidth: 1))
      .shadow(color: FishStyle.shadow.opacity(0.06), radius: 12, y: 4)
    }
    .padding(.trailing, 26).padding(.vertical, 23)
    .runtimeAccessibilityIdentifier("home.find-card", tracksHitRegion: true)
  }

  private var formColumn: some View {
    VStack(alignment: .leading, spacing: 18) {
      Text("FishMeeting")
        .font(.system(size: 34, weight: .bold, design: .rounded))
        .tracking(-1).foregroundStyle(FishStyle.wordmark).fixedSize()
      VStack(alignment: .leading, spacing: Tokens.V1.Space.xs) {
        titleField
        HStack(spacing: Tokens.V1.Space.sm) {
          let directory = tagDirectory
          tagField(
            label: "项目", text: $project,
            suggestions: directory.projects(for: ""), identifier: "home.project"
          ) { chosen in
            client = ""
            project = chosen
          }
        }
        HStack(spacing: Tokens.V1.Space.sm) {
          Label("麦克风", systemImage: session.microphoneRequested ? "mic.fill" : "mic.slash")
            .font(Tokens.V1.Text.strong.font).frame(width: 82, alignment: .leading)
          Toggle("麦克风", isOn: $session.microphoneRequested)
            .labelsHidden().toggleStyle(.v1Switch)
            .help("只在本场启用。默认仅录制电脑声音。")
          if session.microphoneRequested { microphoneField.layoutPriority(1) }
          else { Spacer(minLength: 0) }
          formLabel("语言")
            .runtimeAccessibilityIdentifier("home.language-label")
          V1SegmentedPicker(
            "说话语言", selection: $language,
            options: [.init(.auto, "Auto"), .init(.chinese, "中"), .init(.english, "英")],
            style: .accentOutline,
            segmentHeight: Tokens.V1.Size.homeField - Tokens.V1.Space.s2xs,
            optionIdentifier: { "home.language.\($0.rawValue)" }
          )
          .fixedSize()
          .disabled(isStartBlocked)
          .runtimeAccessibilityIdentifier("home.language")
        }
        .runtimeAccessibilityIdentifier("home.language-row")
        nameAlertBox
      }
    }
  }

  /// 录制中左卡(owner 2026-09-21:「在会议中的时候,首页展示的这个好像有点问题」):
  /// 头部和闲时同一个骨架(徽章 + H1 会名 + 一行副题),副题写「正在记录 · 几点开始 · 客户 · 项目」;
  /// 中间一块毛玻璃是「此刻」:麦克风电平与最近几句实时转写——证明它在录、录到了什么,
  /// 原来这里是一大片空白。下面是录音设备(录制中唯一还能改的一项),卡底「返回会议」。
  /// 计时仍只在轨上走:这里写的是开始时刻,不是跳动的秒数。
  private var recordingColumn: some View {
    VStack(alignment: .leading, spacing: Tokens.V1.Space.md) {
      recordingHeadline
      liveNowBox
      HStack {
        Button(session.isMicrophonePaused ? "开启麦克风" : "关闭麦克风") {
          if session.isMicrophonePaused { session.resumeMicrophone() } else { session.pauseMicrophone() }
        }.disabled(session.connectingMicrophone || isManuallyPaused)
        microphoneField
      }
    }
    .frame(maxHeight: .infinity, alignment: .top)
  }

  /// 「此刻」:麦克风电平(和轨上录制块同一根电平条)加最近几句实时转写,只显示最新的那一截。
  private var liveNowBox: some View {
    VStack(alignment: .leading, spacing: Tokens.V1.Space.xs) {
      HStack(spacing: Tokens.V1.Space.xs) {
        MicLevelBar(level: session.microphoneLevel, isPaused: session.isMicrophonePaused)
        Text(liveNowStatus)
          .font(Tokens.V1.Text.meta.font)
          .foregroundStyle(
            session.isMicrophonePaused || isManuallyPaused
              ? Tokens.V1.Color.warn : Tokens.V1.Color.ink3)
          .runtimeAccessibilityIdentifier("home.recording.live.status")
      }
      Text(recentTranscript ?? "还没有转写到内容")
        .font(Tokens.V1.Text.body.font)
        .foregroundStyle(recentTranscript == nil ? Tokens.V1.Color.ink3 : Tokens.V1.Color.ink2)
        .lineLimit(4)
        .truncationMode(.head)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
    .padding(Tokens.V1.Space.sm)
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    .v1Glass(cornerRadius: Tokens.V1.Radius.lg)
    .accessibilityElement(children: .combine)
    .runtimeAccessibilityIdentifier("home.recording.live")
  }

  /// 「此刻」那一行:主动暂停中写「录音已暂停」(设计系统「主动暂停」),否则说麦克风收没收音。
  private var liveNowStatus: String {
    if isManuallyPaused { return "录音已暂停" }
    return session.isMicrophonePaused ? "麦克风已关闭" : "麦克风在收音"
  }

  /// 主动暂停着(会还没开完、只是休息):左卡照录制中画。合盖暂停按没有在记录画(Shaobo 2026-12-08)。
  private var isManuallyPaused: Bool {
    session.phase == .recording && session.sleepPause?.cause == .manual
  }

  /// 最近几句实时转写连成一段;还没有就返回 nil。
  private var recentTranscript: String? {
    let text = session.liveSegments.suffix(4).map(\.text).joined(separator: " ")
      .trimmingCharacters(in: .whitespacesAndNewlines)
    return text.isEmpty ? nil : text
  }

  /// 左卡卡底的主按钮位:墨青实底、通栏、带图标(参考稿)。
  @ViewBuilder
  private var primaryAction: some View {
    if preparationVisible {
      HomeModelPreparationView(
        manager: modelManager, capabilityID: capabilityID, onStart: onStart)
    } else if isRecording {
      // 录制时主动作换成「返回会议」,而不是留一颗灰掉的「开始记录」。
      // 快捷键 ⌘L 由 app 菜单「会议 › 返回驾驶舱」持有,写进悬停提示,不画键帽。
      Button {
        coordinator.showCockpit()
      } label: {
        Label("返回会议", systemImage: "arrow.uturn.backward")
          .labelStyle(.titleAndIcon)
          .frame(maxWidth: .infinity)
      }
      .buttonStyle(V1ButtonStyle.v1Entry)
      .help("返回会议  ⌘L")
      .runtimeAccessibilityIdentifier("home.return-to-meeting")
    } else {
      // 这一页唯一的主动作。⌘R 由 app 菜单「会议 › 开始一场会议」持有,写进悬停提示。
      Button(action: onStart) {
        Label("开始记录", systemImage: "waveform")
          .labelStyle(.titleAndIcon)
          .frame(maxWidth: .infinity)
      }
      .buttonStyle(V1ButtonStyle.v1Entry)
      .help("开始记录  ⌘R")
      .disabled(isStartBlocked)
      .runtimeAccessibilityIdentifier("home.start-recording")
    }
  }

  /// 搜索 transcript.md 里的原话，
  /// 所以占位字只说「原话」,不承诺它搜不到的东西。
  private var searchField: some View {
    HStack(spacing: 8) {
      Button { searchFocused = true } label: { Image(systemName: "magnifyingglass") }
        .buttonStyle(.plain)
        .keyboardShortcut("f", modifiers: [.command, .shift])
        .help("搜索会议原话  ⇧⌘F").accessibilityLabel("搜索会议原话")
      TextField("搜索会议原话", text: $model.librarySearchQuery)
        .textFieldStyle(.plain)
        .font(Tokens.V1.Text.body.font)
        .foregroundStyle(Tokens.V1.Color.ink)
        .focused($searchFocused)
        .runtimeAccessibilityIdentifier("home.search")
      if !model.librarySearchQuery.isEmpty {
        Button { model.librarySearchQuery = "" } label: { Image(systemName: "xmark.circle.fill") }
          .buttonStyle(.plain).accessibilityLabel("清除搜索")
      } else if !searchFocused {
        Text("⇧⌘F").font(.system(size: 11, weight: .medium))
      }
    }
    .foregroundStyle(Tokens.V1.Color.ink3)
    .padding(.horizontal, 13).frame(height: 32)
    .background(Tokens.V1.Color.raised.opacity(0.92), in: Capsule())
    .overlay(Capsule().strokeBorder(searchFocused ? Tokens.V1.Color.focus : Tokens.V1.Color.rule,
                                   lineWidth: searchFocused ? 1.5 : 1))
  }

  private func formLabel(_ text: String) -> some View {
    Text(text)
      .font(Tokens.V1.Text.body.font)
      .foregroundStyle(Tokens.V1.Color.ink2)
      .lineLimit(1)
      .fixedSize()
  }

  /// 写在框里的标签:ink-2,比占位字(系统占位灰)深一档,两种灰分得开。
  private func inlineLabel(_ text: String) -> some View {
    Text(text)
      .font(Tokens.V1.Text.body.font)
      .foregroundStyle(Tokens.V1.Color.ink2)
      .lineLimit(1)
      .fixedSize()
  }

  /// 输入框的底:浅色下卡面是背景图,白底框浮在图上;深色下卡面是纯 raised,
  /// 框要内凹成 paper-2 才看得出边界。
  private var fieldFill: Color {
    colorScheme == .dark ? Tokens.V1.Color.paper2 : Tokens.V1.Color.raised
  }

  private var fieldStroke: some View {
    RoundedRectangle(cornerRadius: Tokens.V1.Radius.sm)
      .strokeBorder(Tokens.V1.Color.controlRule, lineWidth: Tokens.V1.Size.controlRuleWidth)
  }

  /// 占位字说清不填会怎样,而不是重复左边的标签。
  private var titleField: some View {
    HStack(spacing: Tokens.V1.Space.sm) {
      inlineLabel("会议名称")
      TextField("输入标题（可选）", text: $title)
        .textFieldStyle(.plain)
        .font(Tokens.V1.Text.body.font)
        .runtimeAccessibilityIdentifier("home.meeting-title")
    }
    .padding(.horizontal, Tokens.V1.Space.sm)
    .frame(height: Tokens.V1.Size.homeField)
    .background(fieldFill, in: RoundedRectangle(cornerRadius: Tokens.V1.Radius.sm))
    .overlay(fieldStroke)
    .disabled(isStartBlocked)
  }

  private func tagField(
    label: String, text: Binding<String>, suggestions: [String],
    identifier: String, onSelect: @escaping (String) -> Void
  ) -> some View {
    V1ComboBox(
      label: label, value: text.wrappedValue, suggestions: suggestions, size: .home,
      identifier: identifier
    ) {
      onSelect($0)
      tagDirectory.remember(client: client, project: project)
    }
    .disabled(isStartBlocked)
  }

  /// 整个框都是热区(控制轨麦克风格的教训:只有图标能点,高亮区点了没反应)。
  /// 用 `.button` + `.plain`,不用 `.borderlessButton`——后者会把 label 摊平、撑破给定的框。
  private var microphoneField: some View {
    ChoiceActions {
      Button("自动跟随系统") { session.selectMicrophoneInput(.automatic) }
      ForEach(session.microphoneInputDevices) { device in
        Button(device.name) {
          session.selectMicrophoneInput(.device(uid: device.uid, name: device.name))
        }
      }
    } label: {
      // 框里不再画麦克风图标:左边的标签已经写了「录音设备」,图标占掉的二十来点
      // 正是设备名最缺的那一截(1060 宽窗口实测会被截成「MacBook…」)。
      HStack(spacing: Tokens.V1.Space.xs) {
        inlineLabel("录音设备")
        Text(microphoneName)
          .lineLimit(1)
          .truncationMode(.tail)
          .frame(maxWidth: .infinity, alignment: .leading)
        Image(systemName: "chevron.down")
          .foregroundStyle(Tokens.V1.Color.ink3)
          .accessibilityHidden(true)
      }
      .font(Tokens.V1.Text.body.font)
      .foregroundStyle(Tokens.V1.Color.ink)
      .padding(.horizontal, Tokens.V1.Space.sm)
      .frame(maxWidth: .infinity)
      .frame(height: Tokens.V1.Size.homeField)
      .background(fieldFill, in: RoundedRectangle(cornerRadius: Tokens.V1.Radius.sm))
      .overlay(fieldStroke)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel("录音设备，\(microphoneName)")
    .runtimeAccessibilityIdentifier("home.microphone")
  }

  /// 点名提醒自成一小块(参考稿):标签、开关、一句说明,开着时右端是提醒方式。
  /// 点名提醒是**这一场**的决定(这场开、下场可能不开),所以在入口卡。
  /// 提醒方式是「开了之后再选强度」:关着时它没有任何作用,所以开启后才出现。
  private var nameAlertBox: some View {
    HStack(spacing: Tokens.V1.Space.sm) {
      Label("点名提醒", systemImage: "bell")
        .font(Tokens.V1.Text.strong.font)
        .foregroundStyle(Tokens.V1.Color.ink)
        .frame(width: 82, alignment: .leading)
      Toggle(
        "点名提醒",
        isOn: Binding(
          get: { preferences.preferences.remindersEnabled },
          set: { preferences.setRemindersEnabled($0) })
      )
      .labelsHidden()
      .toggleStyle(.v1Switch)
      // 和设置页「录制时系统声音里叫到你的名字会提醒你」同一个说法,短到 1040 宽的窗里
      // 开着提醒方式时也放得下。
      Text("听到名字时提醒你")
        .font(Tokens.V1.Text.meta.font)
        .foregroundStyle(Tokens.V1.Color.ink3)
        .lineLimit(1)
        .truncationMode(.tail)
        .layoutPriority(-1)
      Spacer(minLength: 0)
      if preferences.preferences.remindersEnabled {
        V1SegmentedPicker(
          "提醒方式",
          selection: Binding(
            get: { preferences.preferences.reminderStyle },
            set: { preferences.setReminderStyle($0) }),
          options: [.init(.quiet, "静默高亮"), .init(.strong, "独立强提醒")],
          // 选中的那一格墨青实底白字(owner 2026-09-21:「用墨绿色来做选中的高亮」)。
          style: .accentFill,
          segmentHeight: Tokens.V1.Size.homeField - Tokens.V1.Space.s2xs
        )
        .fixedSize()
        .transition(.opacity)
      }
    }
    .frame(minHeight: Tokens.V1.Size.homeField)
    .animation(
      .easeOut(duration: Tokens.V1.Motion.fast), value: preferences.preferences.remindersEnabled)
  }

  private var microphoneName: String {
    switch session.microphoneInputStatus {
    case .idle(let target), .pending(let target): return target.device.name
    case .active(let binding, _): return binding.device.name
    case .unready: return "麦克风未就绪"
    }
  }

  /// 入口卡画「正在录的这一场」的条件。只认 `.recording`,不认 `.stopping`:结束或废弃的
  /// 收尾阶段这一场已经在退场,卡上接着画它就是那「一瞬间」的残影(owner 2026-09-21)。
  private var isRecording: Bool {
    arrivedDuringMeeting && session.phase == .recording && !discarding
      && session.sleepPause?.cause != .sleep
  }

  /// 开会表单与「开始记录」何时不可用:录制链路忙时。录音中电脑睡眠、整场暂停着时照常可用,
  /// 点了先结束暂停的那一场再开新的(设计系统「电脑睡眠暂停」)。主动暂停中左卡照录制中画,不从首页开新会议。
  private var isStartBlocked: Bool {
    session.phase.isBusy && !(session.phase == .recording && session.sleepPause?.cause == .sleep)
  }

  /// 录制中左卡的头:和闲时同一个骨架。徽章里是一颗会呼吸的录制点(闲时是摄像机);
  /// 副题的位置写「正在记录 · 几点开始 · 客户 · 项目」,有才写。
  private var recordingHeadline: some View {
    HStack(spacing: Tokens.V1.Space.sm) {
      Group {
        if isManuallyPaused {
          // 红点只表示在录(原则 4):主动暂停中换成同尺寸的琥珀暂停字形,不呼吸。
          Image(systemName: "pause.fill")
            .font(.system(size: Tokens.V1.Space.sm, weight: .bold))
            .foregroundStyle(Tokens.V1.Color.warn)
            .runtimeAccessibilityIdentifier("home.recording.paused")
        } else {
          PulsingDot(color: Tokens.V1.Color.rec, size: Tokens.V1.Space.sm)
        }
      }
        .frame(width: Tokens.V1.Size.homeEntryBadge, height: Tokens.V1.Size.homeEntryBadge)
        .background(
          isManuallyPaused ? Tokens.V1.Color.warnSoft : Tokens.V1.Color.recSoft,
          in: RoundedRectangle(cornerRadius: Tokens.V1.Radius.lg)
        )
        .accessibilityHidden(true)
      VStack(alignment: .leading, spacing: Tokens.V1.Space.s3xs) {
        Text(session.currentTitle ?? "会议")
          .font(Tokens.V1.Text.hero.font)
          .lineLimit(1)
          .truncationMode(.tail)
        HStack(spacing: Tokens.V1.Space.xs) {
          // 主动暂停中不写红字「正在记录」(原则 4:红只表示在录),副题从「几点开始」起;
          // 徽章与「此刻」已经说了暂停,不再加字(PR #331 评审)。
          if !isManuallyPaused {
            Text("正在记录")
              .foregroundStyle(Tokens.V1.Color.rec)
              .runtimeAccessibilityIdentifier("home.recording.state")
          }
          ForEach(Array(recordingFacts.enumerated()), id: \.element) { index, fact in
            if index > 0 || !isManuallyPaused {
              Text("·").foregroundStyle(Tokens.V1.Color.ink4)
            }
            Text(fact).foregroundStyle(Tokens.V1.Color.ink3)
          }
        }
        .font(Tokens.V1.Text.meta.font)
        .lineLimit(1)
        .runtimeAccessibilityIdentifier("home.recording.subtitle")
      }
    }
    .runtimeAccessibilityIdentifier("home.recording")
  }

  /// 副题里「正在记录」后面的几件事:几点开始(不是跳动的秒数)、客户、项目。
  private var recordingFacts: [String] {
    var facts: [String] = []
    if let startedAt = session.startedAt {
      facts.append("\(ChineseDateText.time(startedAt)) 开始")
    }
    if let subtitle = recordingSubtitle { facts.append(subtitle) }
    return facts
  }

  private var recordingSubtitle: String? {
    guard
      let item = model.meetings.first(where: {
        $0.paths.directory == session.currentMeetingDirectory
      })
    else { return nil }
    let parts = [item.project].compactMap { $0 }.filter { !$0.isEmpty }
    return parts.isEmpty ? nil : parts.joined(separator: " · ")
  }

  func pickImportFile() {
    HangSentinel.shared.note("home:import")
    guard !model.isImporting else { return }
    let panel = NSOpenPanel()
    panel.canChooseFiles = true
    panel.canChooseDirectories = false
    panel.allowsMultipleSelection = false
    panel.allowsOtherFileTypes = false
    panel.allowedContentTypes = [.audio, .movie]
    panel.prompt = "下一步"
    guard panel.runModal() == .OK, let url = panel.url else { return }
    model.beginImport(sourceFileURL: url)
  }
}

/// 客户与项目的对应关系,全部从会议库里已有的会议推出来(owner 2026-09-21):
/// 两个都没选时各自列出全部;选了客户,项目只列这个客户下的;先选了项目,客户按它带出来。
/// 两张入口卡共用的边与投影。投影走 sh2(浮起元素),不走 sh3:sh3 的 18px 模糊铺在
/// 宽卡下面读成一圈光晕(owner 2026-09-21「太多发光了」)。深色底上黑影几乎看不出,
/// 两张卡的边界靠这条 1px rule。
private struct EntryCardsLayout: Layout {
  static let findShare: CGFloat = 0.36
  var spacing: CGFloat

  private func widths(for total: CGFloat) -> (start: CGFloat, find: CGFloat) {
    let available = max(0, total - spacing)
    let find = min(
      max(available * Self.findShare, Tokens.V1.Size.homeFindMin), Tokens.V1.Size.homeFindMax)
    return (max(0, available - find), find)
  }

  func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
    guard subviews.count == 2 else { return .zero }
    let total = proposal.width ?? (Tokens.V1.Size.homeFindMax * 2 + spacing)
    let (start, find) = widths(for: total)
    let height = max(
      subviews[0].sizeThatFits(ProposedViewSize(width: start, height: nil)).height,
      subviews[1].sizeThatFits(ProposedViewSize(width: find, height: nil)).height)
    return CGSize(width: total, height: height)
  }

  func placeSubviews(
    in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
  ) {
    guard subviews.count == 2 else { return }
    let (start, find) = widths(for: bounds.width)
    subviews[0].place(
      at: bounds.origin, proposal: ProposedViewSize(width: start, height: bounds.height))
    subviews[1].place(
      at: CGPoint(x: bounds.minX + start + spacing, y: bounds.minY),
      proposal: ProposedViewSize(width: find, height: bounds.height))
  }
}
