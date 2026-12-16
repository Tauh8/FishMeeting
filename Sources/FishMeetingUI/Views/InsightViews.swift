import AppKit
import FishMeetingCore
import ImageIO
import SwiftUI

@MainActor @Observable final class InsightSession {
  private(set) var context = InsightContext()
  var selected = ""
  var notice = ""
  private var version = 0

  func refresh(_ folder: URL?) async {
    guard let folder else { return }
    let current = version
    let result = await Task.detached(priority: .utility) { InsightContext.load(folder) }.value
    guard !Task.isCancelled, version == current else { return }
    context = result
    if result.failed { notice = "无法读取本场标签或截图设置，暂时停用编辑。" }
  }

  func commit(_ change: (inout InsightContext) -> Void) {
    var copy = context
    change(&copy)
    do {
      try copy.save()
      if copy.edits.hidden != context.edits.hidden, let directory = copy.directory {
        MeetingPicture.shared.slidesDidChange.send(directory)
      }
      version += 1
      context = copy
      selected = ""
      notice = ""
    } catch { notice = "无法保存更改，请检查会议目录写入权限。" }
  }

  func matches(_ point: InsightPoint) -> Bool {
    if selected == "" { return true }
    if selected == "*" { return context.edits.overrides[point.id]?.isEmpty == false }
    return context.tags(point).contains { $0.name == selected }
  }

  func show(_ topic: SummaryTopic) -> Bool {
    selected.isEmpty || topic.bullets.contains { matches(InsightPoint($0)) }
  }
}

struct InsightScope<Content: View>: View {
  let directory: URL?
  let points: [InsightPoint]
  @ViewBuilder var content: () -> Content
  @State private var session = InsightSession()
  @State private var manage = false

  private var counts: [String: Int] {
    var result = [String: Int]()
    for point in points {
      for tag in session.context.tags(point) { result[tag.name, default: 0] += 1 }
    }
    return result
  }

  var body: some View {
    VStack(alignment: .leading, spacing: 0) {
      if !points.isEmpty, directory != nil {
        let tags = counts
        HStack(spacing: 8) {
          ScrollView(.horizontal) {
            HStack(spacing: 6) {
              option("", "全部")
              option("*", "我的标记")
              ForEach(tags.keys.sorted(), id: \.self) { tag in
                option(tag, "\(tag)  \(tags[tag] ?? 0)")
              }
            }.padding(.vertical, 3)
          }.scrollIndicators(.hidden)
          Button { manage.toggle() } label: { Image(systemName: "slider.horizontal.3") }
            .buttonStyle(.borderless).help("管理本项目的标签与本场截图")
            .popover(isPresented: $manage) { RulesEditor(session: session, names: tags.keys.sorted()) }
        }.padding(.horizontal, 18).padding(.vertical, 6)
        if !session.notice.isEmpty {
          Text(session.notice).font(.callout).foregroundStyle(.orange).padding(.horizontal, 18)
        }
        if !session.selected.isEmpty && !points.contains(where: session.matches) {
          Text("没有匹配的要点").foregroundStyle(.secondary).padding()
        }
      }
      content().environment(session)
    }
    .task(id: points.map { $0.id + ($0.insight?.slide ?? "") }) {
      await session.refresh(directory)
    }
  }

  private func option(_ key: String, _ title: String) -> some View {
    Button { session.selected = key } label: {
      let active = session.selected == key
      Text(title).font(.system(size: 12, weight: active ? .semibold : .regular))
        .padding(.horizontal, 10).padding(.vertical, 5)
        .foregroundStyle(active ? Tokens.V1.Color.accent : Tokens.V1.Color.ink2)
        .background(active ? Tokens.V1.Color.accentSoft : Tokens.V1.Color.paper2, in: Capsule())
    }.buttonStyle(.plain)
  }
}

struct RulesEditor: View {
  let session: InsightSession
  let names: [String]
  @State private var source = ""
  @State private var target = ""
  @State private var draft = ""
  private var all: [String] { Array(Set(names + session.context.rules.favorites)).sorted() }

  var body: some View {
    VStack(alignment: .leading, spacing: 13) {
      Text(session.context.project.map { $0 + " · 项目标签" } ?? "本场标签").font(.headline)
      HStack {
        TextField("添加常用标签", text: $draft).textFieldStyle(.roundedBorder).onSubmit(add)
        Button("添加", action: add).disabled(InsightTag.clean(draft).isEmpty)
      }
      ScrollView {
        VStack(alignment: .leading, spacing: 10) {
          ForEach(all, id: \.self) { name in
            HStack {
              let pinned = session.context.rules.favorites.contains(name)
              Text(name)
              Spacer()
              Button(pinned ? "取消常用" : "设为常用") {
                session.commit {
                  if pinned { $0.rules.favorites.removeAll { $0 == name } }
                  else { $0.rules.favorites.append(name) }
                }
              }
              Button("合并") { source = name; target = "" }
              Button("停用") { session.commit { $0.rules.blocked.insert(name); $0.rules.favorites.removeAll { $0 == name } } }
            }
          }
          ForEach(session.context.rules.blocked.sorted(), id: \.self) { name in
            HStack { Text(name).foregroundStyle(.secondary); Spacer()
              Button("恢复使用") { session.commit { $0.rules.blocked.remove(name) } }
            }
          }
          ForEach(session.context.rules.aliases.keys.sorted(), id: \.self) { name in
            HStack {
              Text(name + " → " + (session.context.rules.aliases[name] ?? ""))
              Spacer()
              Button("取消合并") { session.commit { $0.rules.aliases[name] = nil } }
            }
          }
        }.buttonStyle(.borderless)
      }.frame(maxHeight: 192)
      if !source.isEmpty {
        HStack {
          Text(source + " →")
          TextField("目标名称", text: $target).textFieldStyle(.roundedBorder)
          Button("确认合并") {
            session.commit { $0.rules.merge(source, into: target) }
            source = ""
          }.disabled(InsightTag.clean(target).isEmpty || InsightTag.clean(target) == source)
        }
      }
      if !session.context.edits.hidden.isEmpty {
        Button("恢复本场已隐藏的 \(session.context.edits.hidden.count) 张截图") {
          session.commit { $0.edits.hidden.removeAll() }
          Task { await session.refresh(session.context.directory) }
        }
      }
    }.padding(18).frame(width: 348).disabled(session.context.failed)
  }

  private func add() {
    let name = InsightTag.clean(draft)
    guard !name.isEmpty else { return }
    session.commit {
      $0.rules.blocked.remove(name)
      if !$0.rules.favorites.contains(name) { $0.rules.favorites.append(name) }
    }
    draft = ""
  }
}

struct InsightDetail: View {
  let point: InsightPoint
  let jump: (TimeInterval) -> Void
  var compact = false
  @Environment(InsightSession.self) private var session: InsightSession?
  @State private var editing = false

  var body: some View {
    if let session, session.context.directory != nil, session.context.allows(point) {
      let tags = session.context.tags(point)
      if !compact || !tags.isEmpty {
      HStack(spacing: 7) {
        ForEach(tags, id: \.name) { tag in
          Button { editing.toggle() } label: {
            Text(tag.name).font(.system(size: 12, weight: .medium))
              .lineLimit(1).padding(.horizontal, 8).padding(.vertical, 3)
              .background(Tokens.V1.Color.accentSoft, in: Capsule())
          }.buttonStyle(.borderless).help(tag.reason ?? "我的标记")
        }
        Button { editing.toggle() } label: {
          Image(systemName: session.context.edits.overrides[point.id] == nil ? "tag" : "tag.fill")
            .font(.system(size: 11)).foregroundStyle(.secondary)
        }.buttonStyle(.borderless).help("编辑标签与查看依据").accessibilityLabel("编辑标签与查看依据")
          .popover(isPresented: $editing) {
            TagEditor(session: session, point: point, jump: jump, original: tags)
          }
      }
      }
      if let slide = point.insight?.slide, let url = session.context.pages[slide] {
        SlidePreview(url: url, time: slide, caption: point.insight?.caption ?? "", jump: jump, compact: compact) {
          guard let ms = Int(url.deletingPathExtension().lastPathComponent) else { return }
          session.commit {
            $0.edits.hidden.insert(ms)
            $0.pages[slide] = nil
          }
        }
      }
    }
  }
}

struct TagEditor: View {
  let session: InsightSession
  let point: InsightPoint
  let jump: (TimeInterval) -> Void
  let original: [InsightTag]
  @State private var labels: [InsightTag] = []
  @Environment(\.dismiss) private var dismiss

  var body: some View {
    VStack(alignment: .leading, spacing: 12) {
      HStack {
        Text("要点标签").font(.headline)
        Spacer()
        if let time = point.time {
          Button("查看原话  " + TranscriptAnchor(seconds: time).timecode) { dismiss(); jump(time) }
            .buttonStyle(.borderless)
        }
      }
      Text(point.text).lineLimit(3).foregroundStyle(.secondary)
      ForEach(labels.indices, id: \.self) { index in
        VStack(alignment: .leading, spacing: 5) {
          HStack {
            TextField("输入标签名", text: Binding(get: { labels.indices.contains(index) ? labels[index].name : "" },
              set: { if labels.indices.contains(index) { labels[index] = InsightTag($0) } }))
              .textFieldStyle(.roundedBorder)
            Button { labels.remove(at: index) } label: { Image(systemName: "minus.circle") }.buttonStyle(.borderless)
          }
          if let reason = labels[index].reason { Text(reason).font(.callout).foregroundStyle(.secondary) }
        }
      }
      if labels.count < 2 {
        Button("＋ 添加标签") { labels.append(InsightTag("")) }.buttonStyle(.borderless)
      }
      if !session.context.rules.favorites.isEmpty {
        ScrollView(.horizontal) {
          HStack {
            ForEach(session.context.rules.favorites, id: \.self) { label in
              Button(label) {
                if let blank = labels.firstIndex(where: { $0.name.isEmpty }) { labels[blank] = InsightTag(label) }
                else if labels.count < 2 { labels.append(InsightTag(label)) }
              }.buttonStyle(.borderless)
            }
          }
        }
      }
      HStack {
        Button("恢复模型标签") { session.commit { $0.edits.overrides[point.id] = nil }; dismiss() }
          .buttonStyle(.borderless)
        Spacer()
        Button("取消") { dismiss() }
        Button("保存") {
          session.commit { $0.edits.overrides[point.id] = $0.rules.normalize(labels) }
          dismiss()
        }.keyboardShortcut(.defaultAction)
      }
    }.frame(width: 320).padding(17)
      .onAppear { labels = original.isEmpty ? [InsightTag("")] : original }
  }
}

private struct SlidePreview: View {
  let url: URL
  let time: String
  let caption: String
  let jump: (TimeInterval) -> Void
  var compact: Bool
  let hide: () -> Void
  @State private var image: CGImage?
  @State private var zoom = false
  @State private var full: CGImage?
  var body: some View {
    VStack(alignment: .leading, spacing: 6) {
      if let image {
        Button { zoom = true } label: {
          Image(decorative: image, scale: 1).resizable().scaledToFit()
            .frame(maxWidth: compact ? 232 : 380, maxHeight: compact ? 134 : 182, alignment: .leading).clipShape(RoundedRectangle(cornerRadius: 8))
        }.buttonStyle(.plain).help("放大查看")
          .sheet(isPresented: $zoom) {
            VStack {
              HStack { Text(caption).lineLimit(2); Spacer(); Button("完成") { zoom = false }.keyboardShortcut(.cancelAction) }
              Image(decorative: full ?? image, scale: 1).resizable().scaledToFit()
                .task { full = await slideThumbnail(url, size: 2560) }
                .onDisappear { full = nil }
            }.padding().frame(minWidth: 560, idealWidth: 900, minHeight: 380, idealHeight: 620)
          }
        HStack {
          Button(time) { if let value = TranscriptAnchor(timecode: time).seconds { jump(value) } }
          Text(caption).foregroundStyle(.secondary)
          Button(action: hide) { Image(systemName: "eye.slash") }.help("隐藏此截图，后续生成和导出均跳过")
        }.buttonStyle(.borderless).font(.caption)
      }
    }.task(id: url) {
      image = nil
      let result = await slideThumbnail(url, size: 760)
      if !Task.isCancelled { image = result }
    }
  }
}

struct InsightChapters: View {
  let points: [InsightPoint]
  let jump: (TimeInterval) -> Void
  @Environment(InsightSession.self) private var session

  var body: some View {
    let filtered = points.filter { session.matches($0) && session.context.allows($0) }
    LazyVStack(alignment: .leading, spacing: 10) {
      ForEach(Array(filtered.enumerated()), id: \.offset) { index, point in
        if !point.heading.isEmpty, index == 0 || filtered[index - 1].heading != point.heading {
          Text(point.heading).font(.headline).padding(.top, 8)
        }
        HStack(alignment: .firstTextBaseline) {
          Text(point.text).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
          if let time = point.time {
            Button(TranscriptAnchor(seconds: time).timecode) { jump(time) }
              .buttonStyle(.borderless).font(.callout.monospacedDigit())
          }
        }
        InsightDetail(point: point, jump: jump)
      }
    }.padding(.horizontal, 16)
  }
}
