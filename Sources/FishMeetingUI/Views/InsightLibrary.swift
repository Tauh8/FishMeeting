import AppKit
import FishMeetingCore
import SwiftUI
import UniformTypeIdentifiers

struct InsightLibrary: View {
  struct Entry: Sendable {
    let meeting: MeetingLibraryItem
    let point: InsightPoint
    let tags: [String]
    let manual: Bool
  }
  let meetings: [MeetingLibraryItem]
  let open: (MeetingLibraryItem, Double?) -> Void
  @Environment(\.dismiss) private var dismiss
  @State private var project = ""
  @State private var tag = ""
  @State private var query = ""
  @State private var manual = false
  @State private var index: [Entry]?
  private var projects: [(String, String)] {
    [("", "全部项目")] + Array(Set(meetings.compactMap(\.project))).sorted().map { ($0, $0) }
  }
  private var filtered: [Entry] {
    (index ?? []).filter { entry in
      (project.isEmpty || entry.meeting.project == project) &&
        (!manual || entry.manual) &&
        (query.isEmpty || [entry.point.text, entry.point.heading, entry.meeting.title, entry.tags.joined(separator: " ")]
          .contains { $0.localizedCaseInsensitiveContains(query) })
    }
  }

  var body: some View {
    VStack(alignment: .leading, spacing: 15) {
      HStack {
        Label("项目知识库", systemImage: "books.vertical").font(.title2.bold())
        Spacer()
        Button("完成") { dismiss() }.keyboardShortcut(.cancelAction)
      }
      HStack {
        ChoiceList(label: "项目", selection: $project, options: projects).frame(width: 180)
        TextField("搜索会议、章节、要点或标签", text: $query).textFieldStyle(.roundedBorder)
        Toggle("我的标记", isOn: $manual)
      }
      if let index {
        let matches = filtered
        let counts = Dictionary(grouping: matches.flatMap(\.tags), by: { $0 }).mapValues(\.count)
        ScrollView(.horizontal) {
          HStack {
            chip("", count: matches.count)
            ForEach(counts.keys.sorted(), id: \.self) { label in chip(label, count: counts[label] ?? 0) }
          }
        }.scrollIndicators(.hidden)
        let results = matches.filter { tag.isEmpty || $0.tags.contains(tag) }
        if results.isEmpty {
          ContentUnavailableView(index.isEmpty ? "还没有可检索的纪要" : "没有匹配的要点",
              systemImage: "text.magnifyingglass",
              description: Text(index.isEmpty ? "会中整理和正式纪要将自动出现在这里。" : "试试其他关键词或标签。"))
        } else {
          Text("\(Set(results.map(\.meeting.id)).count) 场会议 · \(results.count) 条要点")
            .font(.callout).foregroundStyle(.secondary)
          ScrollView {
            LazyVStack(alignment: .leading, spacing: 10) {
              ForEach(Array(results.enumerated()), id: \.offset) { _, entry in
                Button {
                  dismiss()
                  open(entry.meeting, entry.point.time)
                } label: {
                  VStack(alignment: .leading, spacing: 7) {
                    HStack {
                      Text(entry.meeting.title).font(.headline).lineLimit(1)
                      Text(entry.meeting.startedAt.formatted(date: .numeric, time: .shortened))
                        .font(.caption).foregroundStyle(.secondary)
                      Spacer()
                      if let time = entry.point.time {
                        Text(TranscriptAnchor(seconds: time).timecode + " ↗")
                          .monospacedDigit().foregroundStyle(Tokens.V1.Color.accent)
                      }
                    }
                    Text(entry.point.text).lineLimit(4).multilineTextAlignment(.leading)
                    Text(([entry.point.heading] + entry.tags.map { "#" + $0 }).filter { !$0.isEmpty }.joined(separator: "  "))
                      .foregroundStyle(.secondary).font(.callout)
                  }.padding(14).background(Tokens.V1.Color.paper2, in: RoundedRectangle(cornerRadius: 12))
                }.buttonStyle(.plain)
              }
            }
          }
        }
      } else { ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity) }
    }
    .onChange(of: project) { tag = "" }
    .onChange(of: manual) { tag = "" }
    .onChange(of: query) { tag = "" }
    .frame(width: 690, height: 525).padding(24)
    .task {
      let items = meetings
      let worker = Task.detached(priority: .utility) {
        var result = [Entry]()
        for item in items {
          if Task.isCancelled { break }
          let context = InsightContext.load(item.paths.directory, withPages: false)
          var seen = Set<String>()
          for point in InsightContext.points(item.paths) where context.allows(point) {
            let tags = context.tags(point).map(\.name)
            let manual = context.edits.overrides[point.id]?.isEmpty == false
            let key = point.text + "/" + String(point.time ?? -1) + "/" + tags.joined() + "/" + String(manual)
            if seen.insert(key).inserted {
              result.append(Entry(meeting: item, point: point, tags: tags, manual: manual))
            }
          }
        }
        return result
      }
      index = await withTaskCancellationHandler(operation: { await worker.value }, onCancel: { worker.cancel() })
    }
  }

  private func chip(_ name: String, count: Int) -> some View {
    Button { tag = name } label: {
      Text((name.isEmpty ? "全部" : name) + "  \(count)")
        .foregroundStyle(tag == name ? Tokens.V1.Color.accent : Tokens.V1.Color.ink2)
        .padding(.horizontal, 11).padding(.vertical, 6)
        .background(tag == name ? Tokens.V1.Color.accentSoft : Tokens.V1.Color.paper2, in: Capsule())
    }.buttonStyle(.plain)
  }
}

struct IllustratedExportButton: View {
  let item: MeetingLibraryItem
  let document: MeetingMinutesDocument
  @State private var busy = false
  @State private var status = ""
  var body: some View {
    HStack(spacing: 8) {
      Button {
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.html]
        panel.nameFieldStringValue = item.title.replacingOccurrences(of: "/", with: "-") + ".html"
        guard panel.runModal() == .OK, let destination = panel.url else { return }
        let title = item.title, folder = item.paths.directory, doc = document
        busy = true
        status = ""
        Task {
          defer { busy = false }
          do {
            try await Task.detached(priority: .userInitiated) {
              try IllustratedMinutes.export(document: doc, title: title, folder: folder, to: destination)
            }.value
            status = "已导出"
          } catch { status = "导出失败，请检查截图或保存位置" }
        }
      } label: {
        Label(busy ? "正在导出" : "导出图文纪要", systemImage: "square.and.arrow.up")
      }.buttonStyle(.v1Outline).disabled(busy)
      if !status.isEmpty { Text(status).font(.caption).foregroundStyle(.secondary) }
    }
  }
}
