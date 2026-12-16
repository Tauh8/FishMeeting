import AppKit
import Combine
import FishMeetingCore
import SwiftUI

enum AssistantPreference {
  static let alert = "fishmeeting.assistant.alertMode"
  static let privacy = "fishmeeting.assistant.private"
  static let proactive = "fishmeeting.assistant.proactive"
  static let memory = "fishmeeting.assistant.memory"
  static let profile = "fishmeeting.assistant.profile"

  enum Mode: String, CaseIterable { case local = "仅提醒", context = "说明背景", reply = "背景与建议" }
  static var mode: Mode {
    guard MeetingQASettings.isEnabled() else { return .local }
    return Mode(rawValue: UserDefaults.standard.string(forKey: alert) ?? "") ?? .local
  }
  static var hidden: Bool { UserDefaults.standard.bool(forKey: privacy) }
  static var reviews: Bool { MeetingQASettings.isEnabled() && UserDefaults.standard.bool(forKey: proactive) }
  static var profileText: String {
    UserDefaults.standard.bool(forKey: memory) ? UserDefaults.standard.string(forKey: profile) ?? "" : ""
  }
}

struct AssistantCall: Equatable {
  let event: NameAlertEvent
  let phrase: TranscriptSegment
  let text: String
  let direct: Bool

  static func match(event: NameAlertEvent, in segments: [TranscriptSegment]) -> Self? {
    let alias = NameAlertAliasSet([event.aliasText])
    let nearby = segments.suffix(40).filter {
      $0.isFinal && $0.source == .others && $0.t1 >= event.decodedRange.lowerBound - 1
        && $0.t0 <= event.decodedRange.upperBound + 12
    }
    guard let index = nearby.lastIndex(where: {
      $0.t0 <= event.decodedRange.upperBound + 1 && !alias.occurrences(in: $0.text).isEmpty
    }) else { return nil }
    let row = nearby[index]
    var text = row.text
    // The recognizer often ends its first utterance at the name.
    if let next = nearby.dropFirst(index + 1).first, next.t0 - row.t1 < 5,
      next.speakerLabel == row.speakerLabel, !isQuestion(text), text.count < 28 {
      text += " " + next.text
    }
    let aside = ["提到","刚才说","说过","告诉我","负责的","他认为","她认为","的意见是","今天没来"].contains(where: text.contains)
    let direct = isQuestion(text) && (!aside || text.contains("你"))
    return Self(event: event, phrase: row, text: text, direct: direct)
  }

  static func isQuestion(_ text: String) -> Bool {
    ["你看","你来","你能","你觉得","你说","你回答","你负责","您","请","能否","能不能","可以吗","怎么","什么","多少","哪位","哪种","为什么","怎么看","说一下","回答","到没","在吗","在不在","？","?"].contains(where: text.contains)
  }

  func prompt(reply: Bool) -> String {
    let task = reply && direct
      ? "如果确实在向我提问，再给一句可口头说的回答草稿。信息不足时给一句澄清问题。不要冒充本人、虚构进度、承诺或代答点名。"
      : "仅解释背景，不要拟答。"
    return "聚焦 \(MeetingQATimeLabel.format(phrase.t0)) 附近提到我的发言。先用一句话说明正在问什么或为何提到我。如果只提到了名字，明确说明。\(task)合计不超过 90 字，附原话来源。"
  }
}

@MainActor
final class AssistantRuntime: ObservableObject {
  static let shared = AssistantRuntime()
  weak var coordinator: AppCoordinator?
  weak var session: RecordingSession?
  weak var settings: ProviderSettingsStore?
  weak var notes: NotesController?
  private weak var alerts: NameAlertSession?
  var makeClient: (ProviderSettingsStore) throws -> any LLMClient = { try $0.makeLLMClient(for: .meetingQA) }
  var modeProvider: () -> AssistantPreference.Mode = { AssistantPreference.mode }
  var privacyEnabled: () -> Bool = { AssistantPreference.hidden }
  private weak var feed: LiveSummaryFeed?
  let reminders = MeetingReminderTool()
  let reminderPanel = EventReminderPanel()
  private var wasPrivate = false
  var aliases: () -> [String] = { [] }

  func reminderCommand(_ intent: MeetingReminderIntent, directory: URL?) -> MeetingReminderReceipt {
    guard let session, session.phase == .recording, let directory,
      session.currentMeetingDirectory?.standardizedFileURL == directory.standardizedFileURL else {
      return .init("只能在正在记录的会议里设置事件提醒。")
    }
    var canAnalyze = false
    if case .create(let condition) = intent {
      guard session.sleepPause == nil else { return .init("会议已暂停。恢复记录后再设置提醒。") }
      guard session.hasLiveTranscriber else {
        return .init("当前没有实时转写，无法检测事件。请检查「设置 → 模型与服务 → 实时转写」。")
      }
      if condition.usesModel && !privacyEnabled() {
        canAnalyze = feed?.canCheckReminders(in: directory) == true
      }
    }
    let now = max(session.meetingElapsed(at: Date()), session.liveSegments.last?.t1 ?? 0)
    return reminders.handle(intent, in: directory, at: now, aliases: aliases(), modelAvailable: canAnalyze)
  }

  func askAbout(_ hit: MeetingReminderHit) {
    guard let directory = reminders.directory, reminders.hits.contains(hit) else { return }
    reminderPanel.close()
    focus(time: hit.time, question: hit.reminder.condition == .rollCall
      ? "刚才点名有什么要求？我需要怎么回应？"
      : "这句话的背景是什么？我需要做什么？", directory: directory)
  }
  @Published private(set) var call: AssistantCall?
  @Published private(set) var suggestion = ""
  @Published private(set) var checking = false
  @Published private(set) var review: MeetingQAAnswer?
  @Published private(set) var reviewError = ""
  private var tokens = Set<AnyCancellable>()
  private var mentionTask: Task<Void, Never>?
  private var reviewTask: Task<Void, Never>?
  private var activePanel: NSPanel?
  private var lastScope = ""
  private var lastReview: TimeInterval = 0
  private var lastReviewRow: TimeInterval = -1
  private var mentionID = UUID()

  func bind(coordinator: AppCoordinator, session: RecordingSession, settings: ProviderSettingsStore,
            notes: NotesController, feed: LiveSummaryFeed?) {
    self.coordinator = coordinator
    self.settings = settings
    self.notes = notes
    self.feed?.reminderTool = nil
    self.feed = feed
    feed?.reminderTool = reminders
    aliases = { [weak coordinator] in coordinator?.nameAlertPreferences.preferences.aliases ?? [] }
    guard let alerts = coordinator.meetingPresence?.nameAlerts else { return }
    observe(session: session, alerts: alerts, settings: settings)
  }

  func observe(session: RecordingSession, alerts: NameAlertSession, settings: ProviderSettingsStore) {
    guard self.session !== session || self.alerts !== alerts else { return }
    self.settings = settings
    clearCall()
    clearReview()
    tokens.removeAll()
    self.alerts = alerts
    self.session = session
    wasPrivate = privacyEnabled()
    reminders.isPrivate = { [weak self] in self?.privacyEnabled() ?? true }
    reminders.onHit = { [weak self] hit in
      guard let self, let coordinator, self.session?.phase == .recording else { return }
      // The standard name alert already owns the panel and sound for the same utterance.
      if hit.reminder.condition == .myName, let event = alerts.pendingEvent,
        event.decodedRange.upperBound >= hit.time - 1, event.decodedRange.lowerBound <= hit.time + 5 { return }
      reminderPanel.show(hit, runtime: self, sound: coordinator.nameAlertPreferences.preferences.soundEnabled)
    }
    session.finalizedSpeech.sink { [weak self] row in
      guard let self, let session = self.session, let directory = session.currentMeetingDirectory else { return }
      reminders.receive(row, in: directory, speakerNames: session.liveSpeakerNames)
    }.store(in: &tokens)
    alerts.$pendingEvent.removeDuplicates().sink { [weak self] event in
      self?.receive(event)
    }.store(in: &tokens)
    session.$phase.removeDuplicates().sink { [weak self] phase in
      guard let self else { return }
      reminderPanel.close()
      reminders.start(phase == .recording ? self.session?.currentMeetingDirectory : nil)
      guard phase != .recording else { return }
      clearCall()
      clearReview()
      lastReview = 0
      lastReviewRow = -1
      AssistantWindow.shared.closeLive()
    }.store(in: &tokens)
    session.$sleepPause.sink { [weak self] pause in
      guard let self, let session = self.session else { return }
      reminders.setPaused(pause != nil, at: pause?.meetingTime ?? session.meetingElapsed(at: Date()))
      guard pause != nil else { return }
      reminderPanel.close()
      self.clearCall()
      self.clearReview()
    }.store(in: &tokens)
    session.$liveSegments.compactMap { $0.last(where: \.isFinal)?.t1 }.removeDuplicates()
      .throttle(for: .seconds(5), scheduler: RunLoop.main, latest: true)
      .sink { [weak self] _ in self?.considerReview() }.store(in: &tokens)
    lastScope = preferences
    NotificationCenter.default.publisher(for: UserDefaults.didChangeNotification)
      .receive(on: RunLoop.main).sink { [weak self] _ in
        guard let self, lastScope != preferences else { return }
        lastScope = preferences
        if wasPrivate != privacyEnabled() {
          wasPrivate = privacyEnabled()
          reminders.privacyChanged(at: self.session?.meetingElapsed(at: Date()) ?? 0)
          reminderPanel.close()
        }
        if !MeetingQASettings.isEnabled() {
          reminders.start(nil)
          reminderPanel.close()
        } else if reminders.directory == nil, self.session?.phase == .recording {
          reminders.start(self.session?.currentMeetingDirectory)
        }
        clearCall()
        clearReview()
        MeetingQAControllerRegistry.shared.clearHints()
        if !MeetingQASettings.isEnabled() {
          MeetingQAControllerRegistry.shared.stopAll()
          AssistantWindow.shared.close()
        }
      }.store(in: &tokens)
  }

  private var preferences: String {
    "\(AssistantPreference.mode.rawValue)-\(AssistantPreference.hidden)-\(AssistantPreference.reviews)-\(MeetingQASettings.isEnabled())"
  }

  func clearCall() {
    mentionID = UUID()
    mentionTask?.cancel()
    mentionTask = nil
    activePanel?.orderOut(nil)
    activePanel = nil
    call = nil
    suggestion = ""
    checking = false
  }

  private func receive(_ event: NameAlertEvent?) {
    clearCall()
    guard let event, modeProvider() != .local, !privacyEnabled(),
      let directory = session?.currentMeetingDirectory else { return }
    let ticket = mentionID
    let mode = modeProvider()
    reviewTask?.cancel()
    reviewTask = nil
    mentionTask = Task { [weak self] in
      guard let self else { return }
      var last: AssistantCall?
      var stable = 0
      for _ in 0..<32 {
        do { try await Task.sleep(for: .milliseconds(400)) } catch { return }
        guard valid(ticket, event, directory), let session else { return }
        guard let match = AssistantCall.match(event: event, in: session.liveSegments) else { continue }
        if last == match { stable += 1 } else {
          stable = 0
          last = match
        }
        if stable >= (match.direct ? 1 : 7) { break }
      }
      guard let match = last, valid(ticket, event, directory), let session,
        let settings, match == AssistantCall.match(event: event, in: session.liveSegments) else { return }
      let paths = MeetingPaths(directory: directory)
      let policy = await Task.detached {
        (try? MeetingStore().read(from: paths)).map(ExclusionPolicy.init(metadata:))
      }.value
      guard let policy, !policy.isExcluded(speakerLabel: match.phrase.speakerLabel),
        !policy.isExcluded(speakerLabel: match.phrase.named(session.liveSpeakerNames).speakerLabel),
        !policy.normalizedRanges.contains(where: { $0.overlaps(match.phrase.t0...match.phrase.t1) }),
        valid(ticket, event, directory) else { return }
      call = match
      checking = true
      presentIfNeeded()
      var scope = AssistantScope()
      scope.job = .mention
      scope.focus = match.phrase.t0
      let input = MeetingQAQuestion(question: match.prompt(reply: mode == .reply),
        askedAt: session.meetingElapsed(at: Date()), history: [], segments: Array(session.liveSegments.suffix(180)),
        topics: [], meetingPaths: paths, scope: scope)
      do {
        let client = try makeClient(settings)
        let result = try await MeetingQAService.ask(input, client: client, store: MeetingStore()) { _ in }
        guard valid(ticket, event, directory) else { return }
        let relevant = result.sources.contains { source in
          if case .thisMeeting(let t) = source { return abs(t - match.phrase.t0) <= 15 }
          return false
        }
        suggestion = relevant && !result.body.isEmpty
          ? String(result.body.prefix(220)) : "建议缺少原话依据，请先回听。"
      } catch {
        guard valid(ticket, event, directory) else { return }
        suggestion = "暂时无法生成建议，可以回听或在助手中重试。"
      }
      checking = false
    }
  }

  private func valid(_ ticket: UUID, _ event: NameAlertEvent, _ directory: URL) -> Bool {
    !Task.isCancelled && ticket == mentionID && alerts?.pendingEvent == event &&
      session?.currentMeetingDirectory == directory && session?.phase == .recording &&
      session?.sleepPause == nil && modeProvider() != .local && !privacyEnabled()
  }

  private func presentIfNeeded() {
    guard coordinator?.nameAlertPreferences.preferences.reminderStyle == .strong,
      NSApp.isActive == false, let screen = NSScreen.main else { return }
    let rect = screen.visibleFrame
    let panel = NSPanel(contentRect: NSRect(x: rect.maxX - 388, y: rect.minY + 24, width: 364, height: 216),
      styleMask: [.nonactivatingPanel, .borderless], backing: .buffered, defer: false)
    panel.isReleasedWhenClosed = false
    panel.level = .floating
    panel.hidesOnDeactivate = false
    panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
    panel.backgroundColor = .clear
    panel.isOpaque = false
    panel.contentView = NSHostingView(rootView: AssistantCallCard(runtime: self, floating: true))
    activePanel = panel
    panel.orderFrontRegardless()
  }

  func dismissCall() {
    if let call { alerts?.acknowledge(eventID: call.event.id) }
  }

  func followUp(event: NameAlertEvent, draft: String? = nil) {
    guard let session, alerts?.pendingEvent == event, let dir = session.currentMeetingDirectory else { return }
    let time = call?.phrase.t0 ?? event.decodedRange.upperBound
    let text = draft ?? "刚才提到我时，具体在问什么？我可以怎么回答？"
    let hint = !privacyEnabled() && !checking && !suggestion.isEmpty ? suggestion : nil
    focus(time: time, question: text, directory: dir, hint: hint)
    alerts?.acknowledge(eventID: event.id)
  }

  func focus(time: Double, question: String, directory: URL, hint: String? = nil) {
    guard MeetingQASettings.isEnabled() else { return }
    coordinator?.showMainWindow()
    coordinator?.showCockpit()
    let registry = MeetingQAControllerRegistry.shared
    let controller = registry.controller(for: directory)
    controller.followUpHint = hint
    controller.focusTime = time
    controller.draft = question
    registry.requestFocus()
  }

  func clearReview() {
    reviewTask?.cancel()
    reviewTask = nil
    review = nil
    reviewError = ""
  }

  private func considerReview() {
    guard AssistantPreference.reviews, !AssistantPreference.hidden, reviewTask == nil,
      let session, session.phase == .recording, session.sleepPause == nil, let settings,
      let directory = session.currentMeetingDirectory, alerts?.pendingEvent == nil,
      let end = session.liveSegments.last(where: \.isFinal)?.t1, end - lastReviewRow >= 45 else { return }
    let now = session.meetingElapsed(at: Date())
    guard now - lastReview >= 120 else { return }
    lastReview = now
    lastReviewRow = end
    let tasks = feed?.actionItems.map(\.text) ?? []
    var scope = AssistantScope()
    scope.job = .review
    let input = MeetingQAQuestion(
      question: "只检查最近两分钟的新发言，对照较早原话，找明确的前后矛盾、交付风险或可能漏记的待办。只给最重要一条，用「分歧」「风险」或「待办」开头，限 70 字，附来源。没有可靠证据只答「无」。",
      askedAt: now, history: [], segments: session.liveSegments, topics: [],
      meetingPaths: MeetingPaths(directory: directory), scope: scope)
    reviewTask = Task { [weak self] in
      guard let self else { return }
      defer { if !Task.isCancelled { reviewTask = nil } }
      do {
        let client = try makeClient(settings)
        let result = try await MeetingQAService.ask(input, client: client, store: MeetingStore()) { _ in }
        guard !Task.isCancelled, session.currentMeetingDirectory == directory, session.phase == .recording,
          AssistantPreference.reviews, !AssistantPreference.hidden else { return }
        reviewError = ""
        let times = result.sources.compactMap { source -> Double? in
          if case .thisMeeting(let time) = source { return time }
          return nil
        }
        guard times.contains(where: { $0 >= now - 125 }),
          ["分歧","风险","待办"].contains(where: result.body.hasPrefix),
          !result.body.hasPrefix("分歧") || times.count >= 2,
          !tasks.contains(where: { !$0.isEmpty && result.body.contains($0) }) else {
          review = nil
          return
        }
        review = result
      } catch {
        if !Task.isCancelled { reviewError = "主动检查暂不可用" }
      }
    }
  }
}
