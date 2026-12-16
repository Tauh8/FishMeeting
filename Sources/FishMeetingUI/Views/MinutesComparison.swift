import FishMeetingCore
import SwiftUI

struct ProjectMinutesTemplate: View {
  let project: String
  @State private var useDefault = false
  @State private var draft = MinutesTemplate()
  @Environment(\.dismiss) private var dismiss

  var body: some View {
    VStack(alignment: .leading, spacing: 18) {
      Text("项目纪要模板").font(.title2.bold())
      Label(project, systemImage: "folder").foregroundStyle(.secondary)
      Toggle("沿用通用设置", isOn: $useDefault).toggleStyle(.switch)
      if !useDefault {
        HStack {
          ForEach(MinutesTemplate.styles, id: \.self) { style in
            Button { draft.style = style } label: {
              Text(style).padding(.horizontal, 13).padding(.vertical, 8)
                .foregroundStyle(draft.style == style ? Color.accentColor : .secondary)
                .background(Color.accentColor.opacity(draft.style == style ? 0.11 : 0), in: Capsule())
            }.buttonStyle(.plain)
          }
        }
        Text("写作要求").font(.headline)
        TextEditor(text: $draft.instructions).padding(8).frame(height: 125)
          .overlay(RoundedRectangle(cornerRadius: 8).stroke(Tokens.V1.Color.rule))
          .onChange(of: draft.instructions) { _, new in draft.instructions = String(new.prefix(1200)) }
      }
      HStack {
        Text("下次生成纪要时生效").foregroundStyle(.secondary).font(.callout)
        Spacer()
        Button("取消") { dismiss() }.keyboardShortcut(.cancelAction)
        Button("保存") {
          MinutesTemplate.set(useDefault ? nil : draft, project: project)
          dismiss()
        }.keyboardShortcut(.defaultAction)
      }
    }.padding(24).frame(width: 480)
    .onAppear {
      useDefault = MinutesTemplate.saved(project) == nil
      draft = MinutesTemplate.resolve(project: project)
    }
  }
}

struct MinutesComparison: View {
  let item: MeetingLibraryItem
  let history: [MinutesHistoryRevision]
  let sources: MinutesSources?
  let document: MeetingMinutesDocument?
  let onRead: (String?) -> Void
  let onGenerate: (() -> Void)?
  let jump: (Double) -> Void
  @Environment(\.dismiss) private var dismiss
  @State private var selected = ""
  @State private var earlier: MinutesSources?
  @State private var prior: MeetingMinutesDocument?
  @State private var changes = [MinutesChange]()
  @State private var busy = true
  private var versions: [MinutesHistoryRevision] { Array(history.dropLast().reversed()) }
  private var revision: MinutesHistoryRevision? { selected == "latest" ? nil : versions.first { $0.id == selected } ?? versions.first }

  var body: some View {
    VStack(alignment: .leading, spacing: 16) {
      HStack {
        Text("版本与来源").font(.title2.bold())
        Spacer()
        Button("完成") { dismiss() }.keyboardShortcut(.cancelAction)
      }
      if !versions.isEmpty {
        ScrollView(.horizontal) {
          HStack {
            Button("当前版") { selected = "latest" }
              .buttonStyle(.plain).foregroundStyle(revision == nil ? Color.accentColor : .secondary)
            ForEach(versions) { version in
              Button { selected = version.id } label: {
                Text(version.label).padding(.horizontal, 12).padding(.vertical, 7)
                  .foregroundStyle(revision?.id == version.id ? Color.accentColor : .secondary)
                  .background(Color.accentColor.opacity(revision?.id == version.id ? 0.09 : 0), in: Capsule())
              }.buttonStyle(.plain)
            }
          }
        }.scrollIndicators(.hidden)
      }
      Divider()
      ScrollView {
        VStack(alignment: .leading, spacing: 18) {
          if busy {
            ProgressView().controlSize(.small)
          } else if let revision, prior == nil {
            Text(revision.content).textSelection(.enabled)
          } else {
            if revision != nil {
              Text(changes.isEmpty ? "会议结论未变" : "结论变化").font(.headline)
              ForEach(Array(changes.enumerated()), id: \.offset) { _, change in
                VStack(alignment: .leading, spacing: 12) {
                  if let old = change.old { entry("原版", old, earlier, false) }
                  if let new = change.new { entry(change.old == nil ? "新增" : "新版", new, sources, true) }
                }.padding(14).background(Color.accentColor.opacity(0.04), in: RoundedRectangle(cornerRadius: 12))
              }
            }
            Text("核对原话").font(.headline)
            let points = (prior ?? document)?.coreConclusions.map(\.content) ?? []
            let entries = points.isEmpty ? ((prior ?? document)?.keyDiscussions ?? []) : points
            ForEach(Array(entries.enumerated()), id: \.offset) { _, point in
              Text(point.text).font(.system(size: 14, weight: .medium))
              if let time = point.anchor?.seconds {
                if let earlier { quote("生成时", at: time, from: earlier, live: false) }
                quote("当前转写", at: time, from: sources, live: true)
              }
              Divider()
            }
          }
        }.lineSpacing(4).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
      }
      HStack {
        if let revision { Button("阅读原版") { onRead(revision.id) } }
        if document != nil { Button("阅读最新版") { onRead(nil) } }
        Spacer()
        if let onGenerate { Button("重新生成纪要", action: onGenerate).buttonStyle(.borderedProminent) }
      }
    }.padding(24).frame(width: 694, height: 526)
    .task(id: revision?.id) {
      busy = true
      let version = revision, paths = item.paths, current = document
      let (data, old, delta) = await Task.detached(priority: .userInitiated) {
        let data = MinutesComparisonData.load(version, paths: paths)
        let original = data.original.map { MinutesSources($0, directory: paths.directory) }
        let delta = MinutesChange.compare(data.document?.coreConclusions.map(\.content) ?? [],
                                          current?.coreConclusions.map(\.content) ?? [])
        return (data, original, delta)
      }.value
      guard !Task.isCancelled else { return }
      prior = data.document
      earlier = old
      changes = delta
      busy = false
    }
  }

  private func entry(_ label: String, _ point: AnchoredText, _ source: MinutesSources?, _ live: Bool) -> some View {
    VStack(alignment: .leading, spacing: 6) {
      Text(label).font(.caption.bold()).foregroundStyle(live ? Color.accentColor : .secondary)
      Text(point.text)
      if let time = point.anchor?.seconds { quote("原话", at: time, from: source, live: live) }
    }.frame(maxWidth: .infinity, alignment: .leading)
  }

  @ViewBuilder private func quote(_ label: String, at time: Double, from source: MinutesSources?, live: Bool) -> some View {
    HStack(alignment: .firstTextBaseline, spacing: 10) {
      Text(label).font(.caption.weight(.medium)).foregroundStyle(.secondary)
      if live {
        Button(MeetingQATimeLabel.format(time)) { jump(time) }.buttonStyle(.borderless)
      } else {
        Text(MeetingQATimeLabel.format(time)).monospacedDigit()
      }
      if let lines = source?.lookup[Int(time)], !lines.isEmpty {
        Text(lines.map { $0.speaker + " · " + $0.text }.joined(separator: "\n")).foregroundStyle(.secondary)
      } else { Text("此处无对应发言").foregroundStyle(.secondary) }
    }.font(.callout)
  }
}
