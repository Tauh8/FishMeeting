import Foundation
import FishMeetingCore

/// 线程里的一问。
struct MeetingQATurn: Identifiable, Equatable {
  enum State: Equatable {
    /// 正在答;`partial` 是已写出的正文(来源行不在内)。
    case answering(partial: String)
    case answered(MeetingQAAnswer)
    case reminder(MeetingReminderReceipt)
    case failed(advice: LLMRecoveryAdvice?, message: String)
  }

  var id: UUID
  let question: String
  /// 提问时的会议计时(秒)。
  let askedAt: TimeInterval
  var state: State
  var focus: Double?
  var slide: Int?
  var webSearch: MeetingQAWebSearch = .ordinary
}

/// 线程里的一项:一问,或「新问题」分隔线。
enum MeetingQAThreadItem: Identifiable, Equatable {
  case turn(MeetingQATurn)
  case divider(UUID)

  var id: UUID {
    switch self {
    case .turn(let turn): return turn.id
    case .divider(let id): return id
    }
  }
}

/// 提问那一刻从驾驶舱取的材料。
struct MeetingQASnapshot {
  let segments: [TranscriptSegment]
  let topics: [SummaryTopic]
  let meetingDirectory: URL?
  /// 取材料那一刻的会议时刻(`RecordingSession.meetingElapsed`,扣掉睡眠暂停);nil = 不在会中。
  let meetingElapsed: TimeInterval?
}

/// 一场会一个控制器(会议助手)。由 `MeetingQAControllerRegistry` 按会议目录持有,
/// 切页签、切到会议库、主窗重建都不丢;换场时整个换掉。
@MainActor
final class MeetingQAController: ObservableObject {
  @Published private(set) var items: [MeetingQAThreadItem] = []
  @Published var draft = ""
  @Published var quotedPassage: String?
  var runtime = AssistantRuntime.shared
  @Published var mode: AssistantMode = .automatic
  @Published var project = false { didSet { if oldValue != project { session.reset() } } }
  @Published var slide: AssistantSlide?
  @Published var focusTime: Double?
  @Published var followUpHint: String?
  private var restored = false
  private var historyScope = ""
  private var activeID: UUID?
  private var generationScope = ""
  private var currentScope: String {
    "\(project)-\(MeetingQASettings.allowsWebSearch())-\(AssistantPreference.profileText)"
  }

  func restore(_ snapshot: MeetingQASnapshot) async {
    guard !restored, let meetingDirectory else { return }
    let store = store
    let (logs, past) = await Task.detached(priority: .utility) {
      let paths = MeetingPaths(directory: meetingDirectory)
      let logs = MeetingQALog.read(from: paths)
      let meetings = logs.contains(where: { $0.pastIDs != nil })
        ? MeetingQAContextBuilder.pastMeetings(meetingPaths: paths, store: store) : []
      return (logs, meetings)
    }.value
    guard !restored, !Task.isCancelled else { return }
    restored = true
    let times = Set(snapshot.segments.map { Int($0.t0) })
    var previous: [MeetingQAThreadItem] = []
    for entry in logs {
      if entry.kind == MeetingQALogEntry.resetKind {
        previous.append(.divider(UUID()))
      } else if let question = entry.question, let text = entry.answer, entry.outcome == nil {
        var sources = (entry.sources ?? []).compactMap { token -> MeetingQASource? in
          if token == "通用知识" { return .generalKnowledge }
          if let id = entry.pastIDs?[token], let meeting = past.first(where: { $0.meetingID == id }) {
            return .pastMeeting(meeting)
          }
          guard token.hasPrefix("本场 "), let time = MeetingQATimeLabel.parse(String(token.dropFirst(3))),
            times.contains(Int(time)) else { return nil }
          return .thisMeeting(time)
        }
        let links = entry.webLinks
        sources += links.prefix(3).map { .web($0) }
        previous.append(.turn(.init(id: UUID(), question: question, askedAt: entry.askedAt ?? 0,
          state: .answered(.init(body: text, sources: sources, webCitations: links)), slide: entry.slideMS)))
        if entry.localOnly == true, items.isEmpty, !project {
          session.record(.init(question: question, answer: text))
          historyScope = currentScope
        } else { session.reset() }
      }
      if entry.kind == MeetingQALogEntry.resetKind { session.reset() }
    }
    if items.isEmpty { items = previous }
  }
  /// ⌘J 每按一次加一,问答页据此把光标放进输入框。
  @Published private(set) var focusToken = 0
  /// 这一问会不会带上历史纪要;决定预置问题里多不多「上次会留了哪些事没了结？」。
  @Published private(set) var hasPastMinutes = false
  /// 每一问取模型客户端的地方。验证程序换成离线桩,生产不改。
  var makeClient: (ProviderSettingsStore) throws -> any LLMClient = {
    try $0.makeLLMClient(for: .meetingQA)
  }

  let meetingDirectory: URL?
  private var session = MeetingQASession()
  private var task: Task<Void, Never>?
  /// 读写会议目录用的 store。验证程序指向临时会议库,生产不改。
  var store = MeetingStore()
  var diagnostics = DiagnosticEventLedger.shared
  var webFirstBodyTimeout = MeetingQAService.webFirstBodyTimeout

  init(meetingDirectory: URL?) {
    self.meetingDirectory = meetingDirectory
  }

  var isAnswering: Bool {
    items.contains {
      if case .turn(let turn) = $0, case .answering = turn.state { return true }
      return false
    }
  }

  var hasTurns: Bool {
    items.contains { if case .turn = $0 { return true } else { return false } }
  }

  func requestFocus() {
    focusToken += 1
  }

  /// 送出输入框里的问题。正在答时不送(输入框照常可打字)。
  func submitDraft(snapshot: MeetingQASnapshot, settings: ProviderSettingsStore) {
    let question = draft.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !question.isEmpty, !isAnswering else { return }
    draft = ""
    ask(question, snapshot: snapshot, settings: settings)
  }

  /// 直接发一问(预置问题走这里,不碰输入框里打了一半的字)。正在答时不送。
  func ask(_ question: String, snapshot: MeetingQASnapshot, settings: ProviderSettingsStore) {
    guard !question.isEmpty, !isAnswering, snapshot.meetingDirectory?.standardizedFileURL == meetingDirectory?.standardizedFileURL else { return }
    let passage = quotedPassage
    quotedPassage = nil
    let query = passage.map { question + "\n\n引用段落\n「" + String($0.prefix(700)) + "」" } ?? question
    var turn = MeetingQATurn(
      id: UUID(), question: query, askedAt: elapsed(snapshot), state: .answering(partial: ""))
    if let intent = MeetingReminderIntent.parse(question) {
      // This is a local tool receipt, never an LLM answer or reusable prompt history.
      turn.state = .reminder(runtime.reminderCommand(intent, directory: meetingDirectory))
      followUpHint = nil
      focusTime = nil
      slide = nil
      items.append(.turn(turn))
      return
    }
    turn.focus = focusTime
    turn.slide = slide?.id
    focusTime = nil
    slide = nil
    items.append(.turn(turn))
    run(turn: turn, snapshot: snapshot, settings: settings)
  }

  /// 重试 = 同一个问题重发,上下文按此刻重新组装。
  func retry(turnID: UUID, snapshot: MeetingQASnapshot, settings: ProviderSettingsStore) {
    guard snapshot.meetingDirectory?.standardizedFileURL == meetingDirectory?.standardizedFileURL,
      !isAnswering, let index = position(of: turnID), case .turn(var turn) = items[index] else {
      return
    }
    if case .reminder = turn.state { return }
    turn.id = UUID()
    turn.state = .answering(partial: "")
    turn.slide = slide?.id
    slide = nil
    session.reset()
    turn.webSearch = .ordinary
    items[index] = .turn(turn)
    run(turn: turn, snapshot: snapshot, settings: settings)
  }

  /// 「新问题」:线程里画一道分隔,之后的提问不带之前的问答。
  func reset(snapshot: MeetingQASnapshot) {
    quotedPassage = nil
    guard !isAnswering else { return }
    focusTime = nil
    followUpHint = nil
    slide = nil
    guard hasTurns else { return }
    if case .divider = items.last { return }
    session.reset()
    items.append(.divider(UUID()))
    if let directory = meetingDirectory {
      try? MeetingQALog.append(
        .reset(at: elapsed(snapshot)), to: MeetingPaths(directory: directory))
    }
  }

  /// 重新判断有没有历史纪要可带,和组装材料用同一个判断。读盘放在后台。
  func refreshPastMinutes(snapshot: MeetingQASnapshot) async {
    guard project else { hasPastMinutes = false; return }
    let paths = (snapshot.meetingDirectory ?? meetingDirectory).map(MeetingPaths.init(directory:))
    let store = store
    let found = await Task.detached(priority: .utility) {
      !MeetingQAContextBuilder.pastMeetings(meetingPaths: paths, store: store).isEmpty
    }.value
    guard !Task.isCancelled else { return }
    hasPastMinutes = found
  }

  func cancel() {
    task?.cancel()
    task = nil
    if let activeID, let index = position(of: activeID), case .turn(var turn) = items[index] {
      turn.state = .failed(advice: nil, message: "已停止回答")
      items[index] = .turn(turn)
    }
    activeID = nil
  }

  private func run(turn: MeetingQATurn, snapshot: MeetingQASnapshot, settings: ProviderSettingsStore)
  {
    activeID = turn.id
    var scope = AssistantScope()
    scope.mode = mode
    scope.focus = turn.focus
    scope.slideMS = turn.slide
    scope.project = project
    scope.profile = AssistantPreference.profileText
    generationScope = currentScope
    if historyScope != generationScope || turn.slide != nil { session.reset() }
    var history = session.recentHistory
    if let hint = followUpHint, turn.focus != nil, !AssistantPreference.hidden {
      history.append(.init(question: "点名时的背景和建议，仅供理解追问，请核对原话。", answer: hint))
    }
    followUpHint = nil
    let input = MeetingQAQuestion(
      question: turn.question, askedAt: turn.askedAt, history: Array(history.suffix(5)),
      segments: snapshot.segments, topics: snapshot.topics,
      meetingPaths: (snapshot.meetingDirectory ?? meetingDirectory).map(MeetingPaths.init(directory:)),
      allowsWebSearch: MeetingQASettings.allowsWebSearch(), scope: scope)
    let client: any LLMClient
    do {
      // 每一问解析一次当时的选择,问到一半改设置不影响这一问。
      client = try makeClient(settings)
    } catch {
      finish(
        turnID: turn.id, question: turn.question, error: error,
        context: settings.failureContext(feature: .meetingQA, lane: .meetingQA))
      return
    }
    let store = store
    let diagnostics = diagnostics
    let webFirstBodyTimeout = webFirstBodyTimeout
    let turnID = turn.id
    updateWebSearch(
      turnID: turnID,
      policy: MeetingQAWebSearch(
        question: input.question, enabled: input.allowsWebSearch, client: client))
    // 一问最长几分钟;期间控制器由这个任务持有,答完即释放。
    task = Task {
      do {
        let answer = try await MeetingQAService.ask(
          input, client: client, store: store, diagnostics: diagnostics,
          webFirstBodyTimeout: webFirstBodyTimeout,
          onFallback: { reason in
            await self.updateWebSearch(turnID: turnID, policy: .fallback(reason))
          }
        ) { partial in
          Task { @MainActor in self.updatePartial(turnID: turnID, partial: partial) }
        }
        finish(turnID: turnID, question: input.question, answer: answer)
      } catch {
        finish(
          turnID: turnID, question: input.question, error: error,
          context: LLMFailureContext(feature: .meetingQA, configuration: client.configuration))
      }
    }
  }

  private func updateWebSearch(turnID: UUID, policy: MeetingQAWebSearch) {
    guard activeID == turnID, let index = position(of: turnID), case .turn(var turn) = items[index] else { return }
    turn.webSearch = policy
    items[index] = .turn(turn)
  }

  private func updatePartial(turnID: UUID, partial: String) {
    guard activeID == turnID, let index = position(of: turnID), case .turn(var turn) = items[index],
      case .answering(let current) = turn.state,
      // 增量回调经各自的 Task 回到主线程,先后不保证;累计正文只会变长。
      partial.count > current.count
    else { return }
    turn.state = .answering(partial: partial)
    items[index] = .turn(turn)
  }

  private func finish(turnID: UUID, question: String, answer: MeetingQAAnswer) {
    guard activeID == turnID, let index = position(of: turnID), case .turn(var turn) = items[index] else { return }
    activeID = nil
    historyScope = turn.slide == nil ? generationScope : ""
    turn.state = .answered(answer)
    items[index] = .turn(turn)
    session.record(
      MeetingQAExchange(
        question: question, answer: answer.body, hasWebCitations: !answer.webCitations.isEmpty))
    task = nil
  }

  private func finish(
    turnID: UUID, question: String, error: Error, context: LLMFailureContext
  ) {
    guard activeID == turnID, let index = position(of: turnID), case .turn(var turn) = items[index] else { return }
    task = nil
    activeID = nil
    let advice = LLMRecoveryAdvice.project(error, context: context)
    turn.state = .failed(
      advice: advice, message: advice?.message ?? error.localizedDescription)
    items[index] = .turn(turn)
  }

  private func position(of turnID: UUID) -> Int? {
    items.firstIndex { $0.id == turnID }
  }

  private func elapsed(_ snapshot: MeetingQASnapshot) -> TimeInterval {
    snapshot.meetingElapsed.map { max(0, $0) } ?? 0
  }
}

/// 保留近期会话，独立窗口和右栏共享同一份线程。
@MainActor
final class MeetingQAControllerRegistry {
  static let shared = MeetingQAControllerRegistry()

  private var current: MeetingQAController?
  private var recent: [MeetingQAController] = []

  func clearHints() {
    for controller in recent { controller.followUpHint = nil }
  }

  func stopAll() {
    for controller in recent { controller.cancel() }
    recent.removeAll()
    current = nil
  }
  /// ⌘J 在问答页还没出现时按下(主窗刚打开):等控制器建好再补一次取焦。
  private var pendingFocus = false

  func controller(for directory: URL?) -> MeetingQAController {
    let key = directory?.standardizedFileURL
    if let current, current.meetingDirectory == key, recent.first === current { return current }
    let created = recent.first { $0.meetingDirectory == key } ?? MeetingQAController(meetingDirectory: key)
    recent.removeAll { $0 === created }
    recent.insert(created, at: 0)
    if recent.count > 6, let index = recent.lastIndex(where: { $0 !== current && !$0.isAnswering }) {
      recent.remove(at: index)
    }
    if key == AssistantRuntime.shared.session?.currentMeetingDirectory?.standardizedFileURL || current == nil {
      current = created
    }
    return created
  }

  /// ⌘J:切到「问答」页并取焦。
  func requestFocus() {
    UserDefaults.standard.set(
      MeetingQASidebarTab.qa.rawValue, forKey: MeetingQASettings.sidebarTabDefaultsKey)
    if let directory = AssistantRuntime.shared.session?.currentMeetingDirectory {
      controller(for: directory).requestFocus()
    } else if let current {
      current.requestFocus()
    } else {
      pendingFocus = true
    }
  }

  func consumePendingFocus(into controller: MeetingQAController) {
    guard pendingFocus else { return }
    pendingFocus = false
    controller.requestFocus()
  }
}
