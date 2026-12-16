import FishMeetingCore
import SwiftUI

struct DictionaryProjectAction: Identifiable {
  let id = UUID()
  enum Kind { case browse, create, move }
  let kind: Kind
  var words: [String] = []
}

struct DictionaryProjectBar: View {
  @ObservedObject var model: DictionaryPaneModel
  @Binding var action: DictionaryProjectAction?
  private typealias Palette = Tokens.V1.Color

  var body: some View {
    VStack(alignment: .leading, spacing: 9) {
      HStack(spacing: 12) {
        tab(nil)
        Divider().frame(height: 20)
        ScrollViewReader { scroll in
          ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 4) {
              ForEach(model.projects, id: \.self) { name in tab(name).id(name) }
              if model.projects.isEmpty {
                Text("暂无项目").foregroundStyle(Palette.ink3).font(Tokens.V1.Text.meta.font)
              }
            }.frame(height: 36)
          }
          .onChange(of: model.project, initial: true) { _, selected in
            if let selected { scroll.scrollTo(selected, anchor: .center) }
          }
        }
        if !model.projects.isEmpty {
          Button { action = .init(kind: .browse) } label: {
            Image(systemName: "list.bullet").frame(width: 24, height: 28).contentShape(Rectangle())
          }
          .buttonStyle(.plain).foregroundStyle(Palette.ink2)
          .help("查找项目").accessibilityLabel("查找项目")
          .runtimeAccessibilityIdentifier("dictionary.projects.browse")
        }
        Button { action = .init(kind: .create) } label: {
          Label("新建项目", systemImage: "folder.badge.plus")
        }.buttonStyle(.v1Outline).fixedSize()
          .runtimeAccessibilityIdentifier("dictionary.projects.new")
      }
      Text(model.project == nil
        ? "通用词条适用于所有会议。这里的收割箱只显示未归档会议的新词。"
        : "本项目同时使用通用词典。同名词条或别名以项目词典为准。")
        .font(Tokens.V1.Text.meta.font).foregroundStyle(Palette.ink3)
        .padding(.leading, 4)
    }
    .disabled(model.isLoading)
    .runtimeAccessibilityIdentifier("dictionary.projects")
  }

  private func tab(_ project: String?) -> some View {
    let selected = model.project == project
    let section = model.index[project]
    let color = selected ? Palette.accent : Palette.ink2
    let label = project ?? "通用词典"
    let pending = section.harvest.actionable.count
    return Button { if !selected { model.selectProject(project) } } label: {
      HStack(spacing: 6) {
        Image(systemName: project == nil ? "globe" : selected ? "folder.fill" : "folder")
        Text(label).lineLimit(1).truncationMode(.middle).frame(maxWidth: 156).fixedSize(horizontal: true, vertical: false)
        Text("\(section.words.count)").monospacedDigit().font(.system(size: 11, weight: .medium))
          .foregroundStyle(selected ? Palette.accent : Palette.ink3)
        if pending > 0 {
          Circle().fill(Palette.accent).frame(width: 6, height: 6)
        }
      }
      .font(.system(size: 13, weight: selected ? .semibold : .medium))
      .foregroundStyle(color)
      .padding(.horizontal, 12).frame(height: 34)
      .background(selected ? Palette.accentSoft : Color.clear, in: Capsule())
      .contentShape(Capsule())
    }
    .buttonStyle(.plain)
    .accessibilityAddTraits(selected ? .isSelected : [])
    .accessibilityLabel("\(label)，\(section.words.count) 个词条，\(pending) 个待确认")
    .help(pending > 0 ? "\(label) · \(pending) 个待确认" : label)
    .runtimeAccessibilityIdentifier("dictionary.scope." + (project ?? "global"))
  }
}

struct DictionaryProjectSheet: View {
  let action: DictionaryProjectAction
  @ObservedObject var model: DictionaryPaneModel
  @State private var text = ""
  @State private var failure: String?
  @State private var target: String?
  @FocusState private var focused: Bool
  @Environment(\.dismiss) private var dismiss
  private typealias Palette = Tokens.V1.Color

  private var creating: Bool { action.kind == .create }
  private var moving: Bool { action.kind == .move }
  private var name: String? { DictionaryStore.project(text) }
  private var matches: [String] {
    model.projects.filter { text.isEmpty || $0.localizedCaseInsensitiveContains(text.trimmingCharacters(in: .whitespacesAndNewlines)) }
  }
  private var exists: Bool {
    model.projects.contains { DictionaryStore.projectKey($0) == DictionaryStore.projectKey(name) }
  }

  var body: some View {
    VStack(alignment: .leading, spacing: 16) {
      Label(creating ? "新建项目" : moving ? "移动 \(action.words.count) 个词条" : "全部词典",
            systemImage: creating ? "folder.badge.plus" : moving ? "folder" : "books.vertical")
        .font(.system(size: 18, weight: .semibold)).foregroundStyle(Palette.ink)
      if moving {
        Text("从「\(model.scopeTitle)」移到所选词典，已有会议的转写和纪要保持不变。")
          .font(Tokens.V1.Text.meta.font).foregroundStyle(Palette.ink3)
          .fixedSize(horizontal: false, vertical: true)
      }
      TextField(creating ? "项目名称" : "搜索项目", text: $text)
        .textFieldStyle(.plain).focused($focused)
        .padding(.horizontal, 12).frame(height: 36)
        .background(Palette.raised, in: RoundedRectangle(cornerRadius: 9))
        .overlay(RoundedRectangle(cornerRadius: 9).strokeBorder(focused ? Palette.accent : Palette.controlRule))
        .runtimeAccessibilityIdentifier("dictionary.projects.search")
        .onChange(of: text) { _, _ in target = nil; failure = nil }
      if creating {
        Text(exists ? "项目已存在，请换个名字。" : name == nil && !text.isEmpty
          ? "请输入有效的项目名称。" : "新项目也会出现在首页和会议库。")
          .font(Tokens.V1.Text.meta.font).foregroundStyle(Palette.ink3)
      } else {
        ScrollView {
          LazyVStack(spacing: 4) {
            if text.isEmpty || "通用词典".contains(text) { destination(nil) }
            ForEach(matches, id: \.self) { destination($0) }
            if matches.isEmpty && !text.isEmpty && !"通用词典".contains(text) {
              Text("没有匹配的项目").font(Tokens.V1.Text.meta.font).foregroundStyle(Palette.ink3).padding()
            }
          }
        }.frame(height: 220)
      }
      if let failure {
        Text(failure).font(Tokens.V1.Text.meta.font).foregroundStyle(Palette.danger)
          .fixedSize(horizontal: false, vertical: true)
      }
      HStack {
        Spacer()
        Button("取消") { dismiss() }.buttonStyle(.v1Outline).keyboardShortcut(.cancelAction)
        if moving || creating {
          Button(creating ? "创建项目" : "移动") { confirm() }.buttonStyle(.v1Primary)
            .keyboardShortcut(.defaultAction)
            .disabled(model.isLoading || (creating ? name == nil || exists : target == nil))
            .runtimeAccessibilityIdentifier("dictionary.projects.confirm")
        }
      }
    }
    .padding(22).frame(width: 420).background(Palette.paper)
    .onAppear { focused = true }
  }

  private func destination(_ project: String?) -> some View {
    let current = project == model.project
    let selected = moving ? target == DictionaryStore.projectKey(project) : current
    return Button {
      if moving { target = DictionaryStore.projectKey(project); failure = nil }
      else { model.selectProject(project); dismiss() }
    } label: {
      HStack(spacing: 10) {
        Image(systemName: project == nil ? "globe" : "folder").foregroundStyle(Palette.accent)
        Text(project ?? "通用词典").lineLimit(1).truncationMode(.middle)
        Spacer()
        Text(current ? "当前" : "\(model.index[project].words.count) 个词条")
          .font(Tokens.V1.Text.meta.font).foregroundStyle(Palette.ink3)
        if selected { Image(systemName: "checkmark").foregroundStyle(Palette.accent) }
      }
      .padding(.horizontal, 12).frame(height: 38)
      .background(selected ? Palette.accentSoft : Palette.raised, in: RoundedRectangle(cornerRadius: 8))
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain).disabled(moving && current)
  }

  private func confirm() {
    if creating, let name, !exists {
      model.createProject(name)
    } else if moving, let target {
      let destination = model.projects.first { DictionaryStore.projectKey($0) == target }
      guard target.isEmpty || destination != nil else { return }
      do { try model.move(action.words, to: destination) }
      catch { failure = error.localizedDescription; return }
    } else { return }
    dismiss()
  }
}
