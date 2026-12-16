import AppKit
import FishMeetingCore
import SwiftUI

enum MinutesPanel { case actions, assistant }
enum ReaderSheet: String, Identifiable {
  case versions, template, log
  var id: String { rawValue }
}

/// One transcript index for citations, playback and the assistant. Never pass filtered lines to QA.
struct MinutesSources: Sendable {
  let lines: [TranscriptSpeechLine]
  let segments: [TranscriptSegment]
  let directory: URL
  let lookup: [Int: [TranscriptSpeechLine]]

  init(_ snapshot: MeetingTranscriptSnapshot, directory: URL) {
    self.directory = directory
    let metadata = snapshot.metadata
    let policy = ExclusionPolicy(metadata: metadata)
    var groups: [Int: [TranscriptSpeechLine]] = [:]
    var speech = [TranscriptSpeechLine]()
    var entries = [TranscriptSegment]()
    for row in TranscriptSpeakerNaming.rows(in: snapshot.transcript ?? "", names: metadata.speakerNames ?? [:],
                                            overrides: metadata.speakerOverrides ?? [:]) {
      guard case .speech(let line) = row, let time = TranscriptAnchor(timecode: line.timestamp).seconds,
            !policy.isExcluded(speakerLabel: line.originalSpeaker), !policy.isExcluded(speakerLabel: line.speaker),
            !policy.isExcluded(time: time) else { continue }
      speech.append(line)
      groups[Int(time), default: []].append(line)
      entries.append(TranscriptSegment(t0: time, t1: time, text: line.text, isFinal: true,
                                        source: line.isMe ? .me : .others, speaker: line.speaker))
    }
    lines = speech
    segments = entries
    lookup = groups
  }

  var snapshot: MeetingQASnapshot {
    MeetingQASnapshot(segments: segments, topics: [], meetingDirectory: directory, meetingElapsed: segments.last?.t1)
  }
}

struct ReaderActions {
  let sources: MinutesSources?
  let jump: (Double) -> Void
  let ask: ((String, Double?) -> Void)?
  let tasks: () -> Void
  let playback: RecordingInteraction?
}

struct ReaderTask: Identifiable, Equatable {
  let id: UUID
  let text: String
  let owner: String
  let due: String
  let added: Bool
  var ownerMonogram: String {
    for prefix in ["说话人", "发言人"] where owner.hasPrefix(prefix) {
      let suffix = owner.dropFirst(prefix.count).trimmingCharacters(in: .whitespaces)
      if !suffix.isEmpty, suffix.allSatisfy(\.isNumber) { return suffix }
    }
    return String(owner.prefix(1))
  }

  static func field(_ text: String?) -> String {
    guard let text = text?.trimmingCharacters(in: .whitespacesAndNewlines),
          !["待确认", "未提及", "未指定", "未明确", "暂无", "未知", "无", "—", "其他人"].contains(text)
    else { return "" }
    return text
  }
}

struct ReaderTasks<Content: View>: View {
  @ObservedObject var model: TodoPageModel
  let meeting: UUID
  @ViewBuilder var content: ([ReaderTask]) -> Content
  var body: some View {
    let board = model.candidateBoard
    let visible = Set(model.candidateRows.filter { $0.snapshotIndex != nil }.map(\.id))
    let rows = (board.pending + board.added).filter { visible.contains($0.id) && !$0.permanentlyDeleted }.map { line in
      ReaderTask(id: line.id, text: line.title, owner: ReaderTask.field(line.owner),
                 due: ReaderTask.field(line.deadline.replacingOccurrences(of: "原截止：", with: "")), added: board.added.contains { $0.id == line.id })
    }
    content(model.candidateContext?.meetingID == meeting ? rows : [])
  }
}

private enum Part: String, CaseIterable, Identifiable {
  case results = "会议结论", actions = "行动项", discussion = "讨论要点", open = "待确认"
  var id: String { rawValue }
  var icon: String {
    switch self {
    case .results: "flag"
    case .actions: "checkmark.circle"
    case .discussion: "text.alignleft"
    case .open: "questionmark.circle"
    }
  }
}

private struct ReaderPositions: PreferenceKey {
  static let defaultValue: [String: CGFloat] = [:]
  static func reduce(value: inout [String: CGFloat], nextValue: () -> [String: CGFloat]) {
    value.merge(nextValue(), uniquingKeysWith: { _, new in new })
  }
}

struct MinutesReader: View {
  let document: MeetingMinutesDocument
  let item: MeetingLibraryItem
  let tasks: [ReaderTask]
  let actions: ReaderActions
  let sidebarOpen: Bool
  let offset: Binding<CGFloat>
  @State private var current = ""
  @State private var insights = InsightSession()
  @State private var showFilters = false
  @State private var showRules = false
  @State private var showAppendix = false
  @Environment(\.textScale) private var scale
  private var visible: [Part] {
    Part.allCases.filter {
      switch $0 {
      case .results: !conclusions.isEmpty
      case .actions: !tasks.isEmpty
      case .discussion: !document.keyDiscussions.isEmpty || !document.decisions.isEmpty || document.skeleton?.blocks.isEmpty == false
      case .open: !document.openQuestions.isEmpty || !uncertain.isEmpty
      }
    }
  }
  private var conclusions: [AnchoredText] {
    document.coreConclusions.compactMap { $0.content.evidence == .toVerify ? nil : $0.content }
  }
  private var uncertain: [AnchoredText] {
    document.coreConclusions.compactMap { $0.content.evidence == .toVerify ? $0.content : nil }
  }
  private var points: [InsightPoint] { document.keyDiscussions.map(InsightPoint.init) }
  private var tags: [String] { Array(Set(points.flatMap { insights.context.tags($0).map(\.name) })).sorted() }
  private var pending: Int { tasks.filter { !$0.added }.count }

  var body: some View {
    GeometryReader { geometry in
      let outline = !sidebarOpen && geometry.size.width >= 900 && visible.count > 1
      ScrollViewReader { proxy in
        HStack(alignment: .top, spacing: 0) {
          ScrollView {
            VStack(alignment: .leading, spacing: 0) {
              ForEach(visible) { part in
                if part != visible.first { Divider() }
                section(part).id(part.id)
                  .background(GeometryReader { bounds in
                    Color.clear.preference(key: ReaderPositions.self,
                      value: [part.id: bounds.frame(in: .named("minutesReader")).minY])
                  })
              }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 8).padding(.bottom, 64)
          }
          .coordinateSpace(name: "minutesReader")
          .rememberedScrollOffset(offset)
          .onPreferenceChange(ReaderPositions.self) { positions in
            let section = positions.filter { $0.value <= 36 }.max { $0.value < $1.value }?.key ?? ""
            if section != current { current = section }
          }
          if outline {
            VStack(alignment: .leading, spacing: 14) {
              Text("本篇目录").font(.system(size: 12, weight: .semibold)).foregroundStyle(.secondary)
              VStack(alignment: .leading, spacing: 0) {
                ForEach(visible) { part in
                  let active = current.isEmpty ? part == visible.first : part.id == current
                  Button { proxy.scrollTo(part.id, anchor: .top) } label: {
                    HStack(spacing: 14) {
                      Rectangle().fill(active ? Color.accentColor : Tokens.V1.Color.rule)
                        .frame(width: 2, height: 32)
                      Text(part.rawValue).foregroundStyle(active ? Color.accentColor : Tokens.V1.Color.ink2)
                        .fontWeight(active ? .semibold : .regular)
                    }.contentShape(Rectangle())
                  }.buttonStyle(.plain)
                }
              }
            }.padding(.top, 32).padding(.leading, 56).frame(width: 214, alignment: .leading)
          }
        }
        .frame(maxWidth: outline ? 1000 : 810)
        .padding(.horizontal, sidebarOpen ? 20 : 34)
        .frame(maxWidth: .infinity)
      }
    }
    .environment(insights)
    .task(id: item.id + String(describing: item.excludedRanges)) {
      await insights.refresh(item.paths.directory)
    }
    .onReceive(MeetingPicture.shared.slidesDidChange) { url in
      if url == item.paths.directory { Task { await insights.refresh(url) } }
    }
    .runtimeAccessibilityIdentifier("library.one-page")
  }

  private func section(_ part: Part) -> some View {
    VStack(alignment: .leading, spacing: 18) {
      HStack(spacing: 10) {
        Image(systemName: part.icon).font(.system(size: 18)).foregroundStyle(Color.accentColor)
        Text(part.rawValue).font(.system(size: scale.size(19), weight: .semibold))
        if part == .actions && pending > 0 {
          Text("\(pending) 项待确认").foregroundStyle(.secondary).font(.caption)
        }
        Spacer()
        if part == .actions {
          Button("处理待办  ›", action: actions.tasks).buttonStyle(.borderless)
        } else if part == .discussion && !points.isEmpty {
          Button { showFilters.toggle() } label: {
            Label(insights.selected.isEmpty ? "标签" : insights.selected, systemImage: "tag")
          }.buttonStyle(.borderless)
          .popover(isPresented: $showFilters) {
            VStack(alignment: .leading, spacing: 12) {
              ForEach([""] + tags, id: \.self) { name in
                Button(name.isEmpty ? "全部" : name) { insights.selected = name; showFilters = false }
              }
              Divider()
              Button("管理标签与截图…") { showFilters = false; showRules = true }
            }.buttonStyle(.plain).frame(width: 180, alignment: .leading).padding(16)
          }
          .sheet(isPresented: $showRules) {
            VStack { RulesEditor(session: insights, names: tags); Button("完成") { showRules = false }.keyboardShortcut(.cancelAction) }.padding()
          }
        }
      }.padding(.bottom, 2)
      switch part {
      case .results:
        ForEach(Array(conclusions.enumerated()), id: \.offset) { _, point in
          ReaderParagraph(point: point, lead: true, actions: actions)
        }
      case .actions:
        VStack(spacing: 0) {
          ForEach(tasks) { row in
            Button(action: actions.tasks) {
              HStack(alignment: .firstTextBaseline, spacing: 12) {
                Image(systemName: row.added ? "checkmark.circle.fill" : "circle")
                  .foregroundStyle(row.added ? Color.accentColor : Tokens.V1.Color.ink3)
                  .help(row.added ? "已加入待办" : "待确认")
                Text(row.text).font(.system(size: scale.size(14), weight: .medium)).lineSpacing(4)
                  .fixedSize(horizontal: false, vertical: true).frame(maxWidth: .infinity, alignment: .leading)
                if !row.owner.isEmpty {
                  Text(row.ownerMonogram).font(.caption.bold()).foregroundStyle(Color.accentColor)
                    .lineLimit(1).minimumScaleFactor(0.65)
                    .frame(width: 22, height: 22).background(Color.accentColor.opacity(0.09), in: Circle())
                  Text(row.owner).lineLimit(2).foregroundStyle(.secondary)
                }
                if !row.due.isEmpty { Text(row.due).lineLimit(2).foregroundStyle(.secondary) }
              }.padding(.vertical, 12).contentShape(Rectangle())
            }.buttonStyle(.plain)
            if row.id != tasks.last?.id { Divider() }
          }
        }
      case .discussion: discussions
      case .open:
        ForEach(document.openQuestions) { question in
          ReaderParagraph(point: question.content, lead: false, actions: actions)
          if let conflict = question.disagreement {
            ForEach(conflict.positions) { side in
              ReaderParagraph(point: AnchoredText(text: side.speaker + " · " + side.text,
                anchor: side.anchor), lead: false, actions: actions).padding(.leading, 18)
            }
          }
        }
        ForEach(Array(uncertain.enumerated()), id: \.offset) { _, point in
          ReaderParagraph(point: point, lead: false, actions: actions)
        }
      }
    }.padding(.vertical, 28).foregroundStyle(Tokens.V1.Color.ink)
  }

  @ViewBuilder private var discussions: some View {
    let items = document.keyDiscussions.filter { insights.matches(InsightPoint($0)) }
    ForEach(Array(items.enumerated()), id: \.offset) { index, item in
      let heading = item.insight?.section ?? ""
      if !heading.isEmpty && (index == 0 || heading != items[index-1].insight?.section) {
        Text(heading).font(.system(size: scale.size(16), weight: .semibold)).textSelection(.enabled)
      }
      ReaderParagraph(point: item, lead: false, actions: actions)
    }
    if !document.decisions.isEmpty && insights.selected.isEmpty {
      ForEach(document.decisions) { decision in
        DisclosureGroup {
          VStack(alignment: .leading, spacing: 14) {
            ForEach(decision.options) { choice in
              ReaderParagraph(point: AnchoredText(text: choice.speaker + " · " + choice.proposal,
                anchor: choice.anchor), lead: false, actions: actions)
            }
            if !decision.rationale.isEmpty {
              ReaderParagraph(point: AnchoredText(text: decision.rationale, anchor: decision.anchor),
                lead: false, actions: actions)
            }
          }.padding(.top, 10)
        } label: { Text(decision.issue).font(.system(size: 15, weight: .medium)) }
      }
    }
    if let blocks = document.skeleton?.blocks, !blocks.isEmpty && insights.selected.isEmpty {
      DisclosureGroup("详细记录", isExpanded: $showAppendix) {
        ForEach(Array(blocks.enumerated()), id: \.offset) { _, block in
          block.makeView(onJumpToTranscript: actions.jump)
        }
      }
    }
  }
}

struct ReaderParagraph: View {
  let point: AnchoredText
  let lead: Bool
  let actions: ReaderActions
  @State private var expanded = false
  @State private var hovering = false
  @State private var editingTags = false
  @Environment(InsightSession.self) private var session
  @Environment(\.textScale) private var scale
  static func split(_ text: String) -> (String, String) {
    if let mark = text.firstIndex(where: { "：。！？\n".contains($0) }),
       text.distance(from: text.startIndex, to: mark) <= ("：\n".contains(text[mark]) ? 64 : 34),
       mark != text.startIndex {
      let lead = "！？".contains(text[mark]) ? String(text[...mark]) : String(text[..<mark])
      let rest = text[text.index(after: mark)...].trimmingCharacters(in: .whitespacesAndNewlines)
      if rest.isEmpty || ["为", "是", "如下"].contains(where: lead.hasSuffix) { return (text, "") }
      return (lead, rest)
    }
    return (text, "")
  }

  var body: some View {
    let seconds = point.anchor?.seconds
    let quote = seconds.flatMap { actions.sources?.lookup[Int($0)] } ?? []
    let (title, detail) = lead ? Self.split(point.text) : (point.text, "")
    HStack(alignment: .firstTextBaseline, spacing: 12) {
      if lead { Circle().fill(Color.accentColor.opacity(0.78)).frame(width: 6, height: 6).offset(y: -4) }
      VStack(alignment: .leading, spacing: 8) {
        HStack(alignment: .firstTextBaseline, spacing: 9) {
          Text(title).font(.system(size: scale.size(lead ? 16 : 15),
                                    weight: lead && (!detail.isEmpty || title.count <= 34) ? .semibold : .regular))
            .lineSpacing(6).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
          if let seconds {
            Button {
              if quote.isEmpty { actions.jump(seconds) } else { expanded.toggle() }
            } label: {
              Label(MeetingQATimeLabel.format(seconds), systemImage: "waveform")
                .font(.system(size: 11, weight: .medium).monospacedDigit())
                .foregroundStyle(expanded ? Color.accentColor : Tokens.V1.Color.ink2)
                .padding(.horizontal, 7).padding(.vertical, 4)
                .background(Color.accentColor.opacity(expanded ? 0.12 : 0.055), in: RoundedRectangle(cornerRadius: 6))
            }.buttonStyle(.plain).fixedSize().help(expanded ? "收起原话" : "查看原话")
          }
          Spacer(minLength: 0)
          if let ask = actions.ask {
            Button { ask(point.text, seconds) } label: { Image(systemName: "sparkles").foregroundStyle(Color.accentColor) }
              .buttonStyle(.plain).help("引用这段提问").accessibilityLabel("引用这段提问")
              .opacity(hovering ? 1 : 0)
          }
        }
        if !detail.isEmpty {
          Text(detail).font(.system(size: scale.size(15))).lineSpacing(6).foregroundStyle(Tokens.V1.Color.ink2)
            .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
        }
        if expanded, let seconds {
          VStack(alignment: .leading, spacing: 10) {
            if let revision = point.revision {
              Text("原先的说法 · " + revision.originalText).foregroundStyle(.secondary)
              if let reason = revision.reason { Text(reason) }
            }
            ForEach(quote, id: \.index) { line in
              Text(line.speaker + "　" + line.text).lineSpacing(5).textSelection(.enabled)
              HStack(spacing: 16) {
                if let audio = actions.playback, let clip = audio.index.clips[line.index] {
                  Button { audio.toggle(line.index, clip) } label: {
                    let playing = audio.playing == line.index
                    Label(playing ? "停止" : "回听", systemImage: playing ? "stop.fill" : "play.fill")
                  }
                }
                Button("定位原话") { actions.jump(seconds) }
                if let ask = actions.ask { Button("问助手") { ask(line.text, seconds) } }
              }.buttonStyle(.borderless).font(.callout)
            }
          }
          .frame(maxWidth: .infinity, alignment: .leading).padding(14)
          .background(Color.accentColor.opacity(0.045), in: RoundedRectangle(cornerRadius: 10))
        }
        if point.insight?.slide != nil || !session.context.tags(InsightPoint(point)).isEmpty {
          InsightDetail(point: InsightPoint(point), jump: actions.jump, compact: true)
        }
      }
    }
    .popover(isPresented: $editingTags) {
      let entry = InsightPoint(point)
      TagEditor(session: session, point: entry, jump: actions.jump, original: session.context.tags(entry))
    }
    .onHover { hovering = $0 }
    .onChange(of: point) { _, _ in expanded = false }
    .contextMenu {
      Button("编辑标签…") { editingTags = true }
      if let ask = actions.ask { Button("引用这段提问") { ask(point.text, seconds) } }
      Button("复制这段") {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(point.text, forType: .string)
      }
    }
  }
}
