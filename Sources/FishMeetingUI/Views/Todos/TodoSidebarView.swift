import SwiftUI

struct TodoSidebarView: View {
  @ObservedObject var model: TodoPageModel

  var body: some View {
    VStack(alignment: .leading, spacing: Tokens.V1.Space.md) {
      ScrollView {
        VStack(alignment: .leading, spacing: 0) {
          V1SecondaryPanelHeader(title: "智能视图", titleIdentifier: "todos.sidebar.heading") {
            Button {
              model.sidebarVisible = false
            } label: {
              Image(systemName: "sidebar.left")
            }
            .buttonStyle(.v1Icon.height(Tokens.V1.Size.controlSm))
            .help("收起侧栏").accessibilityLabel("收起侧栏")
            .runtimeAccessibilityIdentifier("todos.sidebar.toggle")
          }
          ForEach(TodoScope.allCases) { scope in
            navigation(
              scope.title, symbol: symbol(scope), count: model.count(in: scope),
              selected: !model.isSearching && !model.isShowingRecycleBin && model.selectedClient == nil && model.scope == scope
            ) {
              model.chooseScope(scope)
            }
            .runtimeAccessibilityIdentifier("todos.scope.\(scope.rawValue)")
          }
          if !model.projects(for: "").isEmpty {
            HStack {
              Text("项目").font(Tokens.V1.Text.micro.font).foregroundStyle(Tokens.V1.Color.ink3)
              Spacer()
              if model.selectedProject != nil { Button("全部") { model.chooseClient(nil) }.buttonStyle(.plain) }
            }.padding(Tokens.V1.Space.sm)
            ForEach(model.projects(for: ""), id: \.self) { name in
              navigation(name, symbol: nil, count: model.projectCount(name),
                selected: !model.isSearching && model.selectedProject == name) {
                model.chooseClient(nil, project: name)
              }
            }
          }
        }
      }
      Spacer(minLength: 0)
      if !model.removedItems.isEmpty {
        navigation(
          "回收箱", symbol: "trash", count: model.removedItems.count,
          selected: model.isShowingRecycleBin
        ) { model.showRemoved() }
        .runtimeAccessibilityIdentifier("todos.trash")
      }
    }
    .padding(.horizontal, Tokens.V1.Space.sm)
    .padding(.bottom, Tokens.V1.Space.md)
    .modifier(V1SecondaryPanelSurface())
    .runtimeAccessibilityIdentifier("todos.sidebar")
  }

  private func navigation(
    _ title: String, symbol: String?, count: Int, selected: Bool,
    action: @escaping () -> Void
  ) -> some View {
    Button(action: action) {
      HStack(spacing: Tokens.V1.Space.xs) {
        if let symbol { Image(systemName: symbol).frame(width: Tokens.V1.Size.railIcon) }
        Text(title).lineLimit(1)
        Spacer(minLength: Tokens.V1.Space.s2xs)
        Text("\(count)").monospacedDigit().font(Tokens.V1.Text.micro.font)
      }
    }
    .buttonStyle(V1SecondaryPanelRowStyle(selected: selected))
    .accessibilityLabel("\(title)，\(count) 条")
    .accessibilityAddTraits(selected ? [.isSelected] : [])
  }

  private func symbol(_ scope: TodoScope) -> String {
    switch scope {
    case .open: "line.3.horizontal"
    case .pending: "questionmark.circle"
    case .today: "clock"
    case .overdue: "exclamationmark.circle"
    case .pinned: "pin"
    case .done: "checkmark.circle"
    }
  }
}
