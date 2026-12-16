import AppKit
import FishMeetingCore
import SwiftUI

/// 词典与收割箱共用一份可直接编辑的本地词表。搜索只筛选，写入需要用户明确确认。
public struct DictionaryPageView: View {
  @StateObject private var model: DictionaryPaneModel
  private let onHarvestCountChange: ((Int) -> Void)?
  private let onOpenRecent: ((URL, TimeInterval?) -> Void)?
  private let onDone: (() -> Void)?

  public init(
    store: DictionaryStore, meetingStore: MeetingStore,
    harvestIgnoreStore: HarvestIgnoreStore,
    onHarvestCountChange: ((Int) -> Void)? = nil,
    onOpenRecent: ((URL, TimeInterval?) -> Void)? = nil,
    onDone: (() -> Void)? = nil
  ) {
    _model = StateObject(wrappedValue: DictionaryPaneModel(
      store: store, meetingStore: meetingStore, harvestIgnoreStore: harvestIgnoreStore))
    self.onHarvestCountChange = onHarvestCountChange
    self.onOpenRecent = onOpenRecent
    self.onDone = onDone
  }

  init(model: DictionaryPaneModel, onOpenRecent: @escaping (URL, TimeInterval?) -> Void,
       onDone: @escaping () -> Void) {
    _model = StateObject(wrappedValue: model)
    self.onHarvestCountChange = nil
    self.onOpenRecent = onOpenRecent
    self.onDone = onDone
  }

  public var body: some View {
    VStack(spacing: .zero) {
      WorkspaceTopBar("词典") { EmptyView() }
      DictionarySettingsView(
        model: model,
        onHarvestCountChange: onHarvestCountChange,
        onOpenRecent: onOpenRecent
      )
      .padding(.top, Tokens.V1.Space.md)
    }
    .background(Tokens.V1.Color.paper)
    .onExitCommand { onDone?() }
    .runtimeAccessibilityIdentifier("dictionary.page")
  }
}

public struct DictionarySettingsView: View {
  @StateObject private var model: DictionaryPaneModel
  private let onHarvestCountChange: ((Int) -> Void)?
  private let onOpenRecent: ((URL, TimeInterval?) -> Void)?
  @State private var editor: DictionaryEditRequest?
  @State private var projectAction: DictionaryProjectAction?

  init(model: DictionaryPaneModel, onHarvestCountChange: ((Int) -> Void)?,
       onOpenRecent: ((URL, TimeInterval?) -> Void)?) {
    _model = StateObject(wrappedValue: model)
    self.onHarvestCountChange = onHarvestCountChange
    self.onOpenRecent = onOpenRecent
  }

  private var searchTerm: String { model.query.trimmingCharacters(in: .whitespacesAndNewlines) }

  private func addWord() {
    model.disarmDeletion()
    editor = DictionaryEditRequest(prefill: searchTerm)
  }

  private func quickAdd() {
    let draft = DictionaryDraft(name: searchTerm, aliases: "", existing: model.words)
    guard draft.canSave else { addWord(); return }
    do {
      try model.save(draft)
      selectedWords.removeAll()
    } catch {
      editor = DictionaryEditRequest(prefill: searchTerm, failure: error.localizedDescription)
    }
  }

  public init(
    store: DictionaryStore = DictionaryStore(),
    meetingStore: MeetingStore = MeetingStore(),
    harvestIgnoreStore: HarvestIgnoreStore = HarvestIgnoreStore(),
    onHarvestCountChange: ((Int) -> Void)? = nil,
    onOpenRecent: ((URL, TimeInterval?) -> Void)? = nil
  ) {
    self.onHarvestCountChange = onHarvestCountChange
    self.onOpenRecent = onOpenRecent
    _model = StateObject(
      wrappedValue: DictionaryPaneModel(
        store: store,
        meetingStore: meetingStore,
        harvestIgnoreStore: harvestIgnoreStore
      )
    )
  }

  /// 收割箱「并入现有条目当称呼」的行改写(08-17 #4):把候选词面追加到既有行的
  /// 称呼列表尾部,保持 `主体=称呼1,称呼2` 语法。词面已是该行词面(主体或称呼)时
  /// 返回 nil = 不需要写盘。纯函数,验证程序直接断言行语法。
  public static func mergedLine(_ line: String, adding word: String) -> String? {
    guard let entry = DictionaryEntry.parse(line) else { return nil }
    guard word != entry.canonical, !entry.appellations.contains(word) else {
      return nil
    }
    return "\(entry.canonical)=\((entry.appellations + [word]).joined(separator: ","))"
  }

  /// 搜索同时匹配标准写法与别名。
  public static func matches(_ line: String, keyword: String) -> Bool {
    guard let entry = DictionaryEntry.parse(line) else {
      return line.localizedCaseInsensitiveContains(keyword)
    }
    return entry.allSpokenForms.contains {
      $0.localizedCaseInsensitiveContains(keyword)
    }
  }

  @State private var bulkAction: BulkAction?
  @State private var selectedWords: Set<String> = []
  @State private var managing = false
  private var isSelecting: Bool { managing || !selectedWords.isEmpty }
  @State private var deletionWords: [String]?

  private var selectedVisibleWords: [String] {
    model.visibleWords.filter { selectedWords.contains($0) }
  }

  @State private var selectedHarvestWords: Set<String> = []
  @State private var adoptedForms: [String: String] = [:]
  @State private var expandedHarvestFolds: Set<HarvestFold> = []

  private enum HarvestFold: Hashable {
    case single
    case ignored

    var identifier: String {
      switch self {
      case .single: "single"
      case .ignored: "ignored"
      }
    }
  }

  /// 勾选和采纳只看当前展开的候选。已忽略段没有勾选框。
  private var selectableHarvestItems: [HarvestBoxItem] {
    var items = model.harvest.actionable
    if expandedHarvestFolds.contains(.single) { items += model.harvest.singleMeeting }
    return items
  }

  private var selectedCandidates: [HarvestBoxItem] {
    selectableHarvestItems.filter { selectedHarvestWords.contains($0.id) }
  }

  private var ignorableHarvestItems: [HarvestBoxItem] {
    model.harvest.actionable + model.harvest.singleMeeting
  }

  private struct BulkAction: Identifiable {
    let accepting: Bool
    let words: [String]
    let candidateCount: Int
    var id: Bool { accepting }
  }

  public var body: some View {
    GeometryReader { geometry in
      SettingsPage(fullWidth: true) {
        VStack(alignment: .leading, spacing: Tokens.V1.Space.lg) {
          DictionaryProjectBar(model: model, action: $projectAction)
          if let errorMessage = model.errorMessage {
            DegradedBanner(text: errorMessage)
              .overlay(alignment: .trailing) {
                if model.canDismissWriteError {
                  Button("关闭") { model.dismissWriteError() }
                    .buttonStyle(.v1Outline)
                    .accessibilityLabel("关闭写入失败提示")
                    .runtimeAccessibilityIdentifier("settings.dictionary.error-dismiss")
                }
              }
          }
          HStack(alignment: .top, spacing: Tokens.V1.Space.lg) {
            // AnyView 在这里切断页面类型。收割箱三段加上两层确认框之后，
            // 编 release 时类型替换会在 DictionarySettingsView.body 里死循环。
            AnyView(
              wordsSection.frame(
                width: (geometry.size.width - Tokens.V1.Space.xl * 2 - Tokens.V1.Space.lg) * 3 / 5)
            )
            AnyView(harvestSection.frame(maxWidth: .infinity))
          }
          .frame(
            height: max(
              Tokens.V1.Size.settingsSheetMinHeight,
              geometry.size.height - 124)
          )
          .runtimeAccessibilityIdentifier("settings.dictionary.regions")
          .disabled(model.isLoading || model.readErrorMessage != nil)
        }
      }
    }
    .runtimeAccessibilityIdentifier(
      bulkAction == nil
        ? "settings.dictionary.harvest.confirmation.closed"
        : "settings.dictionary.harvest.confirmation.pending"
    )
    .runtimeAccessibilityIdentifier(
      model.isLoading ? "settings.dictionary.loading" : "settings.dictionary.ready"
    )
    .sheet(item: $projectAction) { action in
      DictionaryProjectSheet(action: action, model: model)
    }
    .onChange(of: model.project) { _, _ in
      managing = false
      selectedWords.removeAll()
      deletionWords = nil
      selectedHarvestWords.removeAll()
      adoptedForms.removeAll()
      expandedHarvestFolds.removeAll()
      bulkAction = nil
    }
    .sheet(item: $editor) { request in
      DictionaryEntryEditor(request: request, model: model) {
        selectedWords.removeAll()
      }
    }
    .runtimeAccessibilityIdentifier(
      deletionWords == nil
        ? "settings.dictionary.deletion.closed" : "settings.dictionary.deletion.pending"
    )
    .onChange(of: model.totalHarvestCount) { _, count in onHarvestCountChange?(count) }
    .onChange(of: model.visibleWords) { _, words in
      selectedWords.formIntersection(words)
    }
    .confirmationDialog(
      "删除所选词条？",
      isPresented: Binding(get: { deletionWords != nil }, set: { if !$0 { deletionWords = nil } }),
      titleVisibility: .visible, presenting: deletionWords
    ) { words in
      Button("删除 \(words.count) 个词条", role: .destructive) {
        model.confirmRemove(words)
        managing = false
        selectedWords.removeAll()
        deletionWords = nil
      }
      Button("取消", role: .cancel) { deletionWords = nil }
    } message: { words in
      Text("将删除这 \(words.count) 个词条及其称呼。此操作无法撤销。")
    }
    .onChange(of: selectableHarvestItems.map(\.id)) { _, words in
      selectedHarvestWords.formIntersection(words)
    }
    .confirmationDialog(
      bulkAction?.accepting == true ? "采纳所选候选？" : "忽略全部候选？",
      isPresented: Binding(get: { bulkAction != nil }, set: { if !$0 { bulkAction = nil } }),
      titleVisibility: .visible, presenting: bulkAction
    ) { action in
      Button(
        action.accepting ? "采纳所选 \(action.candidateCount) 个" : "全部忽略 \(action.candidateCount) 个"
      ) {
        if action.accepting {
          model.harvestAcceptAll(action.words)
        } else {
          model.harvestIgnoreAll(action.words)
        }
        bulkAction = nil
      }
      Button("取消", role: .cancel) { bulkAction = nil }
    } message: { action in
      Text(
        action.accepting
          ? "将这 \(action.candidateCount) 个候选作为新主体加入词典。"
          : "将这 \(action.candidateCount) 个候选加入忽略表，可在「已忽略」里恢复。词典和会议内容保持不变。")
    }
  }

  // MARK: - 常驻词典主区

  private var wordsSection: some View {
    VStack(spacing: .zero) {
      HStack(spacing: Tokens.V1.Space.xs) {
        Text(model.project == nil ? "通用词条" : "项目词条")
          .font(Tokens.V1.Text.heading.font).foregroundStyle(Tokens.V1.Color.ink)
        Text("\(model.words.count) 个")
          .font(Tokens.V1.Text.meta.font).foregroundStyle(Tokens.V1.Color.ink3)
        Spacer(minLength: .zero)
        if !model.visibleWords.isEmpty || isSelecting {
          Button {
            if isSelecting {
              selectedWords.removeAll()
              managing = false
            } else {
              model.disarmDeletion()
              managing = true
            }
          } label: {
            Label(isSelecting ? "完成" : "批量管理", systemImage: isSelecting ? "checkmark" : "checklist")
              .font(Tokens.V1.Text.strong.font).foregroundStyle(Tokens.V1.Color.accent)
          }
          .buttonStyle(.plain)
          .help("选择多个词条，移动到其他词典或删除")
          .runtimeAccessibilityIdentifier("settings.dictionary.manage")
        }
      }
      .padding(.horizontal, Tokens.V1.Space.md)
      .frame(height: Tokens.V1.Size.barHeight)
      .runtimeAccessibilityIdentifier("settings.group.词典.heading")
      regionDivider
      header
      regionDivider
      content
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .runtimeAccessibilityIdentifier("settings.dictionary.words.viewport")
    }
    .modifier(DictionaryRegionSurface())
    .runtimeAccessibilityIdentifier("settings.dictionary.words.region")
  }

  private var regionDivider: some View {
    Rectangle().fill(Tokens.V1.Color.rule).frame(height: Tokens.V1.Size.controlRuleWidth)
  }

  private var header: some View {
    HStack(spacing: Tokens.V1.Space.sm) {
      searchTools
      if !isSelecting {
        Button(action: addWord) {
          Label("添加词条", systemImage: "plus")
        }
        .buttonStyle(.v1Primary)
        .fixedSize()
        .runtimeAccessibilityIdentifier("settings.dictionary.add")
      }
    }
    .padding(.horizontal, Tokens.V1.Space.md)
    .padding(.vertical, Tokens.V1.Space.sm)
  }

  @ViewBuilder
  private var searchTools: some View {
    VStack(alignment: .leading, spacing: Tokens.V1.Space.sm) {
      if isSelecting {
        HStack(spacing: Tokens.V1.Space.xs) {
          harvestCheckbox(
            "全选", isSelected: !selectedVisibleWords.isEmpty && selectedVisibleWords.count == model.visibleWords.count,
            isMixed: !selectedVisibleWords.isEmpty && selectedVisibleWords.count < model.visibleWords.count, showsTitle: false
          ) {
            selectedWords =
              selectedVisibleWords.count == model.visibleWords.count ? [] : Set(model.visibleWords)
          }
          .runtimeAccessibilityIdentifier("settings.dictionary.select-all")
          Text("已选择 \(selectedVisibleWords.count) 个词")
            .font(Tokens.V1.Text.strong.font)
            .runtimeAccessibilityIdentifier(
              "settings.dictionary.selection-count.\(selectedVisibleWords.count)")
          Spacer(minLength: Tokens.V1.Space.xs)
          Button {
            projectAction = .init(kind: .move, words: selectedVisibleWords)
          } label: {
            Label("移动到", systemImage: "folder")
          }.buttonStyle(.v1Outline).fixedSize()
            .disabled(selectedVisibleWords.isEmpty)
            .runtimeAccessibilityIdentifier("settings.dictionary.move-selected")
          Button("删除") { deletionWords = selectedVisibleWords }
            .buttonStyle(.v1Outline)
            .foregroundStyle(Tokens.V1.Color.danger)
            .disabled(selectedVisibleWords.isEmpty)
            .runtimeAccessibilityIdentifier("settings.dictionary.delete-selected")
        }
        .frame(minHeight: Tokens.V1.Size.controlLg)
        .runtimeAccessibilityIdentifier("settings.dictionary.selection-header")
      } else {
        HStack(spacing: Tokens.V1.Space.xs) {
          V1TextField(
            placeholder: "搜索词条或别名",
            text: $model.query, identifier: "settings.dictionary.search"
          )
          if !model.query.isEmpty {
            Button {
              model.query = ""
            } label: {
              Image(systemName: "xmark.circle.fill")
                .font(Tokens.V1.Text.meta.font)
            }
            .buttonStyle(
              IconHoverButtonStyle(base: Tokens.V1.Color.ink4, hover: Tokens.V1.Color.ink2)
            )
            .accessibilityLabel("清空搜索")
          }
        }
      }
    }
  }

  // MARK: - 正文:词条列表 / 两种空态

  @ViewBuilder
  private var content: some View {
    if model.isLoading && model.words.isEmpty {
      ProgressView("正在读取词典…")
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    } else if model.visibleWords.isEmpty {
      let searching = !searchTerm.isEmpty
      VStack(spacing: 10) {
        Image(systemName: searching ? "magnifyingglass" : "character.book.closed")
          .font(.system(size: 26, weight: .medium))
          .foregroundStyle(FishStyle.wordmark)
          .accessibilityHidden(true)
        Text(searching ? "没有找到匹配的词条" : "添加第一个词条")
          .font(Tokens.V1.Text.heading.font)
          .foregroundStyle(Tokens.V1.Color.ink)
        if searching {
          Text(searchTerm)
            .font(.system(size: 15, weight: .medium))
            .lineLimit(2).truncationMode(.middle).help(searchTerm)
          HStack(spacing: 10) {
            Button("编辑后添加", action: addWord).buttonStyle(.v1Outline)
            Button("直接添加", action: quickAdd)
              .buttonStyle(.v1Primary)
              .accessibilityLabel("直接添加「\(searchTerm)」")
              .runtimeAccessibilityIdentifier("settings.dictionary.quick-add")
          }
        } else {
          Text("录入同事姓名、项目名或术语，让纪要统一用词。")
            .font(Tokens.V1.Text.body.font)
            .foregroundStyle(Tokens.V1.Color.ink3)
          Button("添加词条", action: addWord).buttonStyle(.v1Outline)
        }
      }
      .multilineTextAlignment(.center)
      .padding(Tokens.V1.Space.lg)
    } else {
      ScrollViewReader { proxy in
        ScrollView {
          LazyVStack(alignment: .leading, spacing: .zero) {
            ForEach(model.visibleWords, id: \.self) { word in
              DictionaryWordCard(
                word: word,
                isSelected: selectedWords.contains(word),
                isSelecting: isSelecting,
                onSelect: {
                  if !selectedWords.insert(word).inserted { selectedWords.remove(word) }
                },
                isRecentlySaved: model.recentlySaved == word,
                isArmedForDeletion: model.armedDeletionWord == word,
                onEdit: {
                  model.disarmDeletion()
                  editor = DictionaryEditRequest(original: word)
                },
                onMove: { projectAction = .init(kind: .move, words: [word]) },
                onArmDelete: { model.armDeletion(word) },
                onConfirmDelete: { model.confirmRemove(word) },
                onDisarmDelete: { model.disarmDeletion() }
              ).id(word)
            }
          }
        }
        .onChange(of: model.recentlySaved, initial: true) { _, word in
          if let word { proxy.scrollTo(word, anchor: .top) }
        }
      }
    }
  }

  // MARK: - 收割箱

  private var harvestSection: some View {
    VStack(spacing: .zero) {
      HStack(spacing: Tokens.V1.Space.xs) {
        Text("收割箱").font(Tokens.V1.Text.heading.font).foregroundStyle(Tokens.V1.Color.ink)
          .runtimeAccessibilityIdentifier("settings.group.收割箱.heading")
        Text("\(model.actionableHarvestCount) 个候选")
          .font(Tokens.V1.Text.meta.font).foregroundStyle(Tokens.V1.Color.ink3)
          .runtimeAccessibilityIdentifier(
            "settings.dictionary.harvest.count.\(model.actionableHarvestCount)")
        Spacer(minLength: .zero)
        Button("全部忽略") {
          bulkAction = BulkAction(
            accepting: false,
            words: ignorableHarvestItems.flatMap(\.forms),
            candidateCount: ignorableHarvestItems.count
          )
        }
        .buttonStyle(.v1Outline)
        .disabled(ignorableHarvestItems.isEmpty)
        .runtimeAccessibilityIdentifier("settings.dictionary.harvest.ignore-all")
      }
      .padding(.horizontal, Tokens.V1.Space.md)
      .frame(height: Tokens.V1.Size.barHeight)
      regionDivider
      if model.harvest.isEmpty {
        Text("暂无待确认的新词")
          .font(Tokens.V1.Text.meta.font).foregroundStyle(Tokens.V1.Color.ink3)
          .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
          .padding(Tokens.V1.Space.md)
          .runtimeAccessibilityIdentifier("settings.dictionary.harvest.empty")
      } else {
        if !selectableHarvestItems.isEmpty {
          harvestTools
          regionDivider
        }
        ScrollView {
          LazyVStack(alignment: .leading, spacing: .zero) {
            if model.harvest.actionable.isEmpty {
              Text("暂无多场会议中出现的新词")
                .font(Tokens.V1.Text.meta.font)
                .foregroundStyle(Tokens.V1.Color.ink3)
                .frame(maxWidth: .infinity, minHeight: Tokens.V1.Size.control, alignment: .leading)
                .padding(.horizontal, Tokens.V1.Space.sm)
                .runtimeAccessibilityIdentifier("settings.dictionary.harvest.actionable-empty")
            } else {
              harvestTierTitle("值得处理")
                .runtimeAccessibilityIdentifier("settings.dictionary.harvest.tier.actionable")
              ForEach(model.harvest.actionable) { item in harvestRow(item) }
            }
            // 折叠标题和每一行都是 LazyVStack 的直接子项。包进 VStack 后，
            // 展开时 ForEach 会一次建出全部行，几百条已忽略会卡住界面。
            if !model.harvest.singleMeeting.isEmpty {
              harvestFoldButton(
                .single, title: "只出现过一场", count: model.harvest.singleMeeting.count)
              if expandedHarvestFolds.contains(.single) {
                ForEach(model.harvest.singleMeeting) { item in
                  harvestRow(item)
                    .padding(.top, Tokens.V1.Space.xs)
                }
              }
            }
            if !model.harvest.ignored.isEmpty {
              harvestFoldButton(
                .ignored, title: "已忽略", count: model.harvest.ignored.count)
              if expandedHarvestFolds.contains(.ignored) {
                ForEach(model.harvest.ignored) { item in
                  ignoredHarvestRow(item)
                    .padding(.top, Tokens.V1.Space.xs)
                }
              }
            }
          }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .runtimeAccessibilityIdentifier("settings.dictionary.harvest.viewport")
      }
    }
    .modifier(DictionaryRegionSurface())
    .runtimeAccessibilityIdentifier("settings.dictionary.harvest.region")
    .help("纪要中的新词可以直接添加，也可以先修正写法。")
  }

  private var harvestTools: some View {
    HStack(spacing: Tokens.V1.Space.xs) {
      harvestCheckbox(
        "全选",
        isSelected: !selectableHarvestItems.isEmpty
          && selectedCandidates.count == selectableHarvestItems.count,
        isMixed: !selectedCandidates.isEmpty
          && selectedCandidates.count < selectableHarvestItems.count
      ) {
        selectedHarvestWords =
          selectedCandidates.count == selectableHarvestItems.count
          ? [] : Set(selectableHarvestItems.map(\.id))
      }
      .runtimeAccessibilityIdentifier("settings.dictionary.harvest.select-all")
      Spacer(minLength: .zero)
      if !selectedCandidates.isEmpty {
        Button {
          bulkAction = BulkAction(
            accepting: true,
            words: selectedCandidates.map(adoptedForm),
            candidateCount: selectedCandidates.count
          )
        } label: {
          Text("采纳所选 \(selectedCandidates.count) 个")
            .runtimeAccessibilityIdentifier(
              "settings.dictionary.harvest.selection-count.\(selectedCandidates.count)")
        }
        .accessibilityValue("\(selectedCandidates.count)")
        .buttonStyle(.v1Outline)
        .runtimeAccessibilityIdentifier("settings.dictionary.harvest.accept-selected")
      }
    }
    .padding(.horizontal, Tokens.V1.Space.md)
    .padding(.vertical, Tokens.V1.Space.sm)
  }

  private func harvestTierTitle(_ title: String) -> some View {
    Text(title)
      .font(Tokens.V1.Text.body.font)
      .foregroundStyle(Tokens.V1.Color.ink)
      .frame(maxWidth: .infinity, minHeight: Tokens.V1.Size.control, alignment: .leading)
      .padding(.horizontal, Tokens.V1.Space.sm)
  }

  /// 折叠段与会议右栏「待办候选」同一写法：chevron、正文字、次级计数。
  /// 只返回标题按钮。行由调用方直接放进 LazyVStack，不能再包一层 VStack。
  private func harvestFoldButton(_ fold: HarvestFold, title: String, count: Int) -> some View {
    let expanded = expandedHarvestFolds.contains(fold)
    return Button {
      if expanded {
        expandedHarvestFolds.remove(fold)
      } else {
        expandedHarvestFolds.insert(fold)
      }
    } label: {
      HStack(spacing: Tokens.V1.Space.xs) {
        Image(systemName: expanded ? "chevron.down" : "chevron.right")
          .font(Tokens.V1.Text.micro.font)
          .foregroundStyle(Tokens.V1.Color.ink3)
        Text(title)
          .font(Tokens.V1.Text.body.font)
          .foregroundStyle(Tokens.V1.Color.ink)
        Text("\(count)")
          .font(Tokens.V1.Text.meta.font)
          .foregroundStyle(Tokens.V1.Color.ink3)
      }
      .frame(maxWidth: .infinity, minHeight: Tokens.V1.Size.control, alignment: .leading)
      .padding(.horizontal, Tokens.V1.Space.sm)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .runtimeAccessibilityIdentifier(
      "settings.dictionary.harvest.fold.\(fold.identifier).\(count)")
  }

  private func harvestRow(_ item: HarvestBoxItem) -> some View {
    let adopted = adoptedForm(item)
    return HStack(alignment: .top, spacing: Tokens.V1.Space.xs) {
      harvestCheckbox(
        "选择「\(adopted)」", isSelected: selectedHarvestWords.contains(item.id),
        showsTitle: false
      ) {
        if !selectedHarvestWords.insert(item.id).inserted {
          selectedHarvestWords.remove(item.id)
        }
      }
      .runtimeAccessibilityIdentifier("settings.dictionary.harvest.select.\(item.text)")
      VStack(alignment: .leading, spacing: Tokens.V1.Space.s2xs) {
        harvestAdoptedLine(item, adopted: adopted)
        harvestRecentLine(item)
        if item.transcriptForms != [adopted] {
          Text("转写里写作：\(item.transcriptForms.joined(separator: "、"))")
            .font(Tokens.V1.Text.meta.font)
            .foregroundStyle(Tokens.V1.Color.ink3)
            .fixedSize(horizontal: false, vertical: true)
            .runtimeAccessibilityIdentifier(
              "settings.dictionary.harvest.transcript.\(item.text).\(item.transcriptForms.joined(separator: "、"))"
            )
        }
        harvestActions(item, adopted: adopted)
          .padding(.top, Tokens.V1.Space.s2xs)
      }
    }
    .padding(.horizontal, Tokens.V1.Space.sm)
    .padding(.vertical, Tokens.V1.Space.sm)
    .frame(minHeight: Tokens.V1.Size.controlLg + Tokens.V1.Space.md)
    .frame(maxWidth: .infinity, alignment: .leading)
    .overlay(alignment: .bottom) {
      Rectangle().fill(Tokens.V1.Color.rule).frame(height: Tokens.V1.Size.controlRuleWidth)
    }
    .runtimeAccessibilityIdentifier("settings.dictionary.harvest.row.\(item.text)")
  }

  @ViewBuilder
  private func harvestAdoptedLine(_ item: HarvestBoxItem, adopted: String) -> some View {
    let options = harvestFormOptions(item)
    if options.count > 1 {
      ChoiceList(label: "采用写法", selection: adoptedBinding(item),
        options: options.map { ($0, $0) })
        .frame(maxWidth: 240)
      .accessibilityLabel("「\(item.text)」的采用写法")
      .accessibilityValue(adopted)
      .runtimeAccessibilityIdentifier("settings.dictionary.harvest.form.\(item.text)")
    } else {
      Text(adopted)
        .font(Tokens.V1.Text.body.font)
        .foregroundStyle(Tokens.V1.Color.ink)
        .lineLimit(1)
        .truncationMode(.middle)
        .help(adopted)
    }
  }

  /// 计数单独一行。最近会议另起一行：标题占余下宽度并尾部截断，时间码不折行。
  private func harvestRecentLine(_ item: HarvestBoxItem) -> some View {
    VStack(alignment: .leading, spacing: Tokens.V1.Space.s2xs) {
      Text("共 \(item.totalCount) 次 · \(item.meetingCount) 场")
        .font(Tokens.V1.Text.meta.font)
        .foregroundStyle(Tokens.V1.Color.ink3)
        .lineLimit(1)
        .truncationMode(.tail)
        .frame(maxWidth: .infinity, alignment: .leading)
        .runtimeAccessibilityIdentifier("settings.dictionary.harvest.counts.\(item.text)")
      HStack(alignment: .firstTextBaseline, spacing: Tokens.V1.Space.s2xs) {
        Text("最近：")
          .font(Tokens.V1.Text.meta.font)
          .foregroundStyle(Tokens.V1.Color.ink3)
          .lineLimit(1)
          .fixedSize(horizontal: true, vertical: false)
        Button {
          openRecent(item)
        } label: {
          Text(item.recent.title)
            .lineLimit(1)
            .truncationMode(.tail)
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .font(Tokens.V1.Text.meta.font)
        .foregroundStyle(Tokens.V1.Color.accent)
        .lineLimit(1)
        .frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .layoutPriority(-1)
        .help(item.recent.title)
        .accessibilityLabel("打开「\(item.recent.title)」的完整转写")
        .runtimeAccessibilityIdentifier("settings.dictionary.harvest.recent.\(item.text)")
        if let timecode = item.recent.anchor?.timecode {
          Button {
            openRecent(item)
          } label: {
            Text(timecode)
              .lineLimit(1)
              .fixedSize(horizontal: true, vertical: false)
          }
          .buttonStyle(.plain)
          .font(Tokens.V1.Text.timecode.font)
          .foregroundStyle(Tokens.V1.Color.accent)
          .lineLimit(1)
          .fixedSize(horizontal: true, vertical: true)
          .layoutPriority(1)
          .accessibilityLabel("回跳转写 \(timecode)")
          .runtimeAccessibilityIdentifier(
            "settings.dictionary.harvest.recent-time.\(item.text)")
        }
      }
      .frame(maxWidth: .infinity, alignment: .leading)
    }
    .frame(maxWidth: .infinity, alignment: .leading)
  }

  private func harvestActions(_ item: HarvestBoxItem, adopted: String) -> some View {
    HStack(spacing: Tokens.V1.Space.xs) {
      Button {
        model.disarmDeletion()
        editor = DictionaryEditRequest(prefill: adopted, harvest: item)
      } label: {
        Label("修改后添加", systemImage: "pencil")
      }
      .buttonStyle(.v1Outline)
      .runtimeAccessibilityIdentifier("settings.dictionary.harvest.edit.\(item.text)")
      Button("直接添加") { model.harvestAddNewSubject(adopted) }
        .buttonStyle(.v1Quiet)
        .runtimeAccessibilityIdentifier("settings.dictionary.harvest.new.\(item.text)")
      Menu {
        ForEach(model.mergeTargets, id: \.self) { canonical in
          Button("作为「\(canonical)」的别名") {
            model.harvestMerge(adopted, into: canonical)
          }
        }
      } label: {
        Text("并入")
      }
      .menuStyle(.borderlessButton)
      .fixedSize()
      .disabled(model.mergeTargets.isEmpty)
      .accessibilityLabel("将「\(adopted)」并入现有词条")
      .runtimeAccessibilityIdentifier("settings.dictionary.harvest.merge.\(item.text)")
      Spacer(minLength: 0)
      Button("忽略") { model.harvestIgnore(item.forms) }
        .buttonStyle(.plain)
        .foregroundStyle(Tokens.V1.Color.ink3)
        .help("可在「已忽略」中恢复")
        .runtimeAccessibilityIdentifier("settings.dictionary.harvest.ignore.\(item.text)")
    }
    .font(Tokens.V1.Text.meta.font)
    .lineLimit(1)
  }

  private func ignoredHarvestRow(_ item: HarvestBoxItem) -> some View {
    HStack(alignment: .top, spacing: Tokens.V1.Space.xs) {
      VStack(alignment: .leading, spacing: Tokens.V1.Space.s2xs) {
        Text(item.text)
          .font(Tokens.V1.Text.body.font)
          .foregroundStyle(Tokens.V1.Color.ink)
          .lineLimit(1)
          .truncationMode(.middle)
          .help(item.text)
        harvestRecentLine(item)
        if item.transcriptForms != [item.text] {
          Text("转写里写作：\(item.transcriptForms.joined(separator: "、"))")
            .font(Tokens.V1.Text.meta.font)
            .foregroundStyle(Tokens.V1.Color.ink3)
            .fixedSize(horizontal: false, vertical: true)
            .runtimeAccessibilityIdentifier(
              "settings.dictionary.harvest.transcript.\(item.text).\(item.transcriptForms.joined(separator: "、"))"
            )
        }
      }
      Spacer(minLength: .zero)
      Button("恢复") { model.harvestRestore(item.forms) }
        .buttonStyle(.v1Quiet)
        .fixedSize()
        .accessibilityLabel("恢复「\(item.text)」")
        .runtimeAccessibilityIdentifier("settings.dictionary.harvest.restore.\(item.text)")
    }
    .padding(.horizontal, Tokens.V1.Space.sm)
    .padding(.vertical, Tokens.V1.Space.sm)
    .frame(minHeight: Tokens.V1.Size.controlLg + Tokens.V1.Space.md)
    .frame(maxWidth: .infinity, alignment: .leading)
    .overlay(alignment: .bottom) {
      Rectangle().fill(Tokens.V1.Color.rule).frame(height: Tokens.V1.Size.controlRuleWidth)
    }
    .runtimeAccessibilityIdentifier("settings.dictionary.harvest.row.\(item.text)")
  }

  private func adoptedForm(_ item: HarvestBoxItem) -> String {
    adoptedForms[item.id] ?? item.text
  }

  private func adoptedBinding(_ item: HarvestBoxItem) -> Binding<String> {
    Binding(
      get: { adoptedForm(item) },
      set: { adoptedForms[item.id] = $0 }
    )
  }

  private func harvestFormOptions(_ item: HarvestBoxItem) -> [String] {
    var options = [item.text]
    for form in item.transcriptForms where !options.contains(form) { options.append(form) }
    return options
  }

  private func openRecent(_ item: HarvestBoxItem) {
    onOpenRecent?(item.recent.directory, item.recent.anchor?.seconds)
  }

  private func harvestCheckbox(
    _ title: String, isSelected: Bool, isMixed: Bool = false,
    showsTitle: Bool = true, action: @escaping () -> Void
  ) -> some View {
    DictionarySelectionCheckbox(
      title: title, isSelected: isSelected, isMixed: isMixed,
      showsTitle: showsTitle, action: action)
  }

}

// MARK: - 词条卡片

private struct DictionaryWordCard: View {
  let word: String
  let isSelected: Bool
  let isSelecting: Bool
  let onSelect: () -> Void
  let isRecentlySaved: Bool
  let isArmedForDeletion: Bool
  let onEdit: () -> Void
  let onMove: () -> Void
  let onArmDelete: () -> Void
  let onConfirmDelete: () -> Void
  let onDisarmDelete: () -> Void

  @State private var isHovering = false
  @State private var isHoveringEdit = false
  @State private var isHoveringDelete = false

  private var entry: DictionaryEntry? { DictionaryEntry.parse(word) }

  var body: some View {
    HStack(spacing: Tokens.V1.Space.xs) {
      Text(entry?.canonical ?? word)
        .font(Tokens.V1.Text.body.font)
        .foregroundStyle(Tokens.V1.Color.ink)
        .lineLimit(1)
        .truncationMode(.tail)
        .help(entry?.canonical ?? word)
        .onTapGesture(count: 2, perform: onEdit)
        .layoutPriority(1)
      if let entry, !entry.appellations.isEmpty {
        let aliases = entry.appellations.joined(separator: "、")
        Text(aliases)
          .font(Tokens.V1.Text.meta.font)
          .foregroundStyle(Tokens.V1.Color.ink3)
          .lineLimit(1).help(aliases)
          .onTapGesture(count: 2, perform: onEdit)
          .accessibilityLabel("别名 \(aliases)")
      }
      Spacer(minLength: .zero)
      // 用 opacity 而不是 if:悬停按钮始终在布局树里,鼠标移入不会把卡片撑变形。
      // 间距 8、字号 12(2026-07-30 用户实测:原 spacing 2 / 10.5 号太挤,分不清也易误触)。
      HStack(spacing: Tokens.V1.Space.xs) {
        Button(action: onMove) {
          Image(systemName: "folder").foregroundStyle(Tokens.V1.Color.ink3)
        }
        .help("移动到其他词典")
        .accessibilityLabel("移动「\(word)」到其他词典")
        .runtimeAccessibilityIdentifier("dictionary.move.\(word)")
        Button(action: onEdit) {
          Image(systemName: "pencil")
            .foregroundStyle(isHoveringEdit ? Tokens.V1.Color.ink : Tokens.V1.Color.ink3)
        }
        .help("编辑")
        .onHover { isHoveringEdit = $0 }
        .accessibilityLabel("编辑「\(word)」")
        Button {
          if isArmedForDeletion {
            onConfirmDelete()
          } else {
            onArmDelete()
          }
        } label: {
          Image(systemName: isArmedForDeletion ? "trash.fill" : "trash")
            .foregroundStyle(
              isHoveringDelete || isArmedForDeletion ? Tokens.V1.Color.danger : Tokens.V1.Color.ink3
            )
        }
        .help(isArmedForDeletion ? "再点一次确认删除" : "删除")
        .onHover { isHoveringDelete = $0 }
        .accessibilityLabel(isArmedForDeletion ? "确认删除「\(word)」" : "删除「\(word)」")
      }
      .buttonStyle(.plain)
      .font(Tokens.V1.Text.meta.font)
      .opacity(isHovering && !isSelecting ? 1 : 0)
      .allowsHitTesting(isHovering && !isSelecting)
      .accessibilityHidden(!isHovering || isSelecting)
      DictionarySelectionCheckbox(
        title: "选择「\(word)」", isSelected: isSelected,
        showsTitle: false, action: onSelect
      )
      .runtimeAccessibilityIdentifier("settings.dictionary.select.\(word)")
      .opacity(isHovering || isSelecting ? 1 : 0)
      .allowsHitTesting(isHovering || isSelecting)
      .accessibilityHidden(!isHovering && !isSelecting)
      .runtimeAccessibilityIdentifier(
        isHovering || isSelecting
          ? "settings.dictionary.checkbox.visible.\(word)"
          : "settings.dictionary.checkbox.hidden.\(word)")
    }
    .padding(.horizontal, Tokens.V1.Space.md)
    .frame(maxWidth: .infinity)
    .frame(height: Tokens.V1.Size.railItem.height)
    .background(
      isRecentlySaved
        ? Tokens.V1.Color.accentSoft
        : isHovering || isSelected ? Tokens.V1.Color.paper3 : Tokens.V1.Color.raised
    )
    .overlay(alignment: .bottom) {
      Rectangle().fill(Tokens.V1.Color.rule).frame(height: Tokens.V1.Size.controlRuleWidth)
    }

    .onHover { hovering in
      isHovering = hovering
      if !hovering {
        onDisarmDelete()
      }
    }
    // 双击本名编辑；勾选框与行尾按钮不参与双击识别。
    .help("双击编辑")
    .accessibilityElement(children: .contain)
    .accessibilityLabel(entry?.canonical ?? word)
    // 勾选框随悬停显示，旁白用户仍能随时进入或退出选择态。
    .accessibilityAction(named: isSelected ? "取消选择" : "选择", onSelect)
    .runtimeAccessibilityIdentifier("settings.dictionary.word.\(word)")
  }
}

private struct DictionaryEditRequest: Identifiable {
  let id = UUID()
  var original: String? = nil
  var prefill = ""
  var harvest: HarvestBoxItem? = nil
  var failure: String? = nil
}

private struct DictionaryEntryEditor: View {
  let request: DictionaryEditRequest
  @ObservedObject var model: DictionaryPaneModel
  let onSaved: () -> Void
  @Environment(\.dismiss) private var dismiss
  @State private var name: String
  @State private var aliases: String
  @State private var batchText: String
  @State private var isBatch = false
  @State private var failure: String?
  @State private var lastSaved: String?
  @FocusState private var focus: Field?
  private enum Field { case name, aliases, batch }

  init(request: DictionaryEditRequest, model: DictionaryPaneModel, onSaved: @escaping () -> Void) {
    self.request = request
    self.model = model
    self.onSaved = onSaved
    let line = request.original ?? request.prefill
    let entry = request.harvest == nil ? DictionaryEntry.parse(line) : nil
    _name = State(initialValue: entry?.canonical ?? line)
    _aliases = State(initialValue: entry?.appellations.joined(separator: "、") ?? "")
    _batchText = State(initialValue: line)
    _failure = State(initialValue: request.failure)
  }

  private var isAdding: Bool { request.original == nil && request.harvest == nil }

  private var draft: DictionaryDraft {
    if isBatch { return DictionaryDraft(batch: batchText, existing: model.words) }
    return DictionaryDraft(name: name, aliases: aliases, existing: model.words, editing: request.original)
  }

  /// 用户把错写改成已收录的名字时，只需收起原候选。
  private var knownName: String? {
    guard request.harvest != nil, aliases.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    else { return nil }
    let key = name.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    return model.words.lazy.compactMap(DictionaryEntry.parse).first {
      $0.allSpokenForms.contains { $0.lowercased() == key }
    }?.canonical
  }

  var body: some View {
    let preview = draft
    let known = knownName
    VStack(alignment: .leading, spacing: 16) {
      HStack(spacing: 10) {
        Image(systemName: isAdding ? "book.closed" : "pencil.line")
          .font(.system(size: 16, weight: .semibold))
          .foregroundStyle(FishStyle.wordmark)
          .frame(width: 34, height: 34)
          .background(Tokens.V1.Color.accentSoft, in: RoundedRectangle(cornerRadius: 11))
        Text(isAdding ? "添加词条" : request.harvest == nil ? "编辑词条" : "修改后添加")
          .font(.system(size: 18, weight: .semibold))
        Spacer()
        if isAdding {
          V1SegmentedPicker("添加方式", selection: $isBatch,
            options: [.init(false, "单个"), .init(true, "批量")], fills: true).frame(width: 146)
        }
      }
      Label(model.scopeTitle, systemImage: model.project == nil ? "globe" : "folder")
        .font(Tokens.V1.Text.meta.font).foregroundStyle(Tokens.V1.Color.accent)
        .lineLimit(1).truncationMode(.middle)
      if let item = request.harvest {
        VStack(alignment: .leading, spacing: 4) {
          Text("识别结果  \(item.forms.joined(separator: "、"))")
            .lineLimit(2).help(item.forms.joined(separator: "、"))
          Text("只收录你填写的内容，原会议记录保持不变。").foregroundStyle(.secondary)
        }
        .font(.callout)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(12).background(Tokens.V1.Color.accentSoft, in: RoundedRectangle(cornerRadius: 10))
      }
      if isBatch {
        VStack(alignment: .leading, spacing: 7) {
          Text("每行一个词条，可直接粘贴").font(.headline)
          TextEditor(text: $batchText)
            .font(.system(size: 14)).scrollContentBackground(.hidden)
            .focused($focus, equals: .batch)
            .padding(8).frame(height: 128)
            .modifier(V1FormSurface(focused: focus == .batch))
            .accessibilityLabel("批量词条")
            .runtimeAccessibilityIdentifier("settings.dictionary.batch")
          Text("带别名时可写成「张明=小张、张工」。").font(.callout).foregroundStyle(.secondary)
        }
      } else {
        input("标准写法", "例如 张明、星河项目", text: $name, field: .name)
        input("别名或称呼（选填）", "例如 小张、张工", text: $aliases, field: .aliases)
      }
      feedback(preview, known: known)
        .font(.callout)
        .lineLimit(3)
        .frame(maxWidth: .infinity, minHeight: 20, alignment: .leading)
      Divider()
      HStack(spacing: 10) {
        if isAdding && !isBatch {
          Button("添加并继续") { save(again: true) }
            .buttonStyle(.v1Quiet)
            .disabled(!preview.canSave || model.isLoading)
        }
        Spacer()
        Button("取消") { dismiss() }
          .buttonStyle(.v1Outline)
          .keyboardShortcut(.cancelAction)
        Button(known != nil ? "确认已收录" : request.original != nil ? "保存" : isBatch ? "批量添加" : "添加") {
          save()
        }
        .buttonStyle(.v1Primary)
        .keyboardShortcut(.return, modifiers: isBatch ? [.command] : [])
        .disabled((!preview.canSave && known == nil) || model.isLoading || preview.lines.first == request.original && request.original != nil)
        .runtimeAccessibilityIdentifier("settings.dictionary.save")
      }
    }
    .padding(24).frame(width: 466)
    .foregroundStyle(Tokens.V1.Color.ink)
    .background(Tokens.V1.Color.paper)
    .onAppear { focus = .name }
    .onChange(of: isBatch) { _, batch in
      failure = nil
      focus = batch ? .batch : .name
    }
    .onChange(of: name) { _, _ in failure = nil }
    .onChange(of: aliases) { _, _ in failure = nil }
    .onChange(of: batchText) { _, _ in failure = nil }
    .interactiveDismissDisabled()
  }

  private func input(_ title: String, _ hint: String, text: Binding<String>, field: Field) -> some View {
    VStack(alignment: .leading, spacing: 7) {
      Text(title).font(.headline)
      TextField(hint, text: text)
        .textFieldStyle(.plain)
        .font(.system(size: 14))
        .focused($focus, equals: field)
        .onSubmit { save() }
        .padding(.horizontal, 11).frame(height: 36)
        .modifier(V1FormSurface(focused: focus == field))
        .accessibilityLabel(title)
        .runtimeAccessibilityIdentifier(field == .name ? "settings.dictionary.name" : "settings.dictionary.aliases")
    }
  }

  @ViewBuilder
  private func feedback(_ preview: DictionaryDraft, known: String?) -> some View {
    if let failure {
      Text(failure).foregroundStyle(Tokens.V1.Color.danger).help(failure)
    } else if let known {
      Text("「\(known)」已在词典中，确认后将原候选移至「已忽略」。").foregroundStyle(.secondary)
    } else if let issue = preview.issue {
      Text(issue).foregroundStyle(Tokens.V1.Color.warn).help(issue)
    } else if isBatch {
      let count = preview.skipped.count
      Text("将添加 \(preview.lines.count) 个词条" + (count > 0 ? "，跳过 \(count) 个重复项" : ""))
        .help(preview.skipped.joined(separator: "、"))
        .foregroundStyle(.secondary)
    } else if let lastSaved, name.isEmpty {
      Label("已添加「\(lastSaved)」", systemImage: "checkmark.circle.fill")
        .foregroundStyle(Tokens.V1.Color.accent)
    } else {
      Text("纪要使用标准写法。多个别名用顿号或逗号隔开。").foregroundStyle(.secondary)
    }
  }

  private func save(again: Bool = false) {
    guard !model.isLoading else { return }
    let preview = draft
    do {
      if knownName != nil, let item = request.harvest {
        try model.harvestIgnoreStore.ignoreAll(item.forms)
        model.reload()
      } else {
        guard preview.canSave, preview.lines.first != request.original else { return }
        try model.save(preview, replacing: request.original, harvest: request.harvest)
      }
      onSaved()
      if again {
        lastSaved = name
        name = ""
        aliases = ""
        batchText = ""
        focus = .name
      } else {
        dismiss()
      }
    } catch {
      failure = error.localizedDescription
    }
  }
}

// MARK: - 状态

/// 词典页的状态与落盘。
///
/// 每次写入之后都从磁盘回读一遍:`DictionaryStore` 会做去空行、去重、保序,
/// 界面直接显示回读结果,才不会出现「界面上有两个示例产品、文件里只有一个」。
@MainActor
final class DictionaryPaneModel: ObservableObject {
  @Published private(set) var words: [String] = []
  @Published private(set) var isLoading = false
  private var reloadTask: Task<Void, Never>?
  @Published var query = ""
  @Published private(set) var writeErrorMessage: String?
  @Published private(set) var readErrorMessage: String?
  /// 写失败优先于读失败:reload 成功不得盖掉尚未关闭的写入提示。
  var errorMessage: String? { writeErrorMessage ?? readErrorMessage }
  var canDismissWriteError: Bool { writeErrorMessage != nil }
  /// 两段式删除的武装词:悬停离开或 5 秒后复位。
  @Published private(set) var armedDeletionWord: String?
  /// 刚保存成功的词:对应卡片闪一下青色作回执,时长与字段级「已保存」共用一个常量。
  @Published private(set) var recentlySaved: String?
  /// 收割箱三段。组头和角标只数 `actionable`。
  @Published private(set) var harvest = HarvestBoxSections.empty

  @Published private(set) var project: String?
  @Published private(set) var index = DictionaryProjectIndex()
  var projects: [String] { index.projects }
  var scopeTitle: String { project ?? "通用词典" }
  var actionableHarvestCount: Int { harvest.actionable.count }
  var totalHarvestCount: Int { index.totalPending }
  private var editingStore: DictionaryStore { store.scoped(to: project) }
  var harvestIgnoreStore: HarvestIgnoreStore { baseIgnores.scoped(to: project) }
  private let projectDirectory: ClientProjectDirectory

  /// internal:壳里的设置页要把同一个 store 交给词典分区,不另开一个。
  let store: DictionaryStore
  private let meetingStore: MeetingStore
  let baseIgnores: HarvestIgnoreStore
  private var flashTask: Task<Void, Never>?
  private var deleteArmTask: Task<Void, Never>?

  init(
    store: DictionaryStore,
    meetingStore: MeetingStore = MeetingStore(),
    harvestIgnoreStore: HarvestIgnoreStore = HarvestIgnoreStore(),
    projectDirectory: ClientProjectDirectory? = nil
  ) {
    self.store = store
    self.meetingStore = meetingStore
    self.baseIgnores = harvestIgnoreStore
    self.projectDirectory = projectDirectory ?? ClientProjectDirectory()
    // 首帧只安排读取；会议枚举与纪要解码不占主线程。
    reload()
  }

  var visibleWords: [String] {
    let keyword = query.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !keyword.isEmpty else { return words }
    return words.filter { DictionarySettingsView.matches($0, keyword: keyword) }
  }

  func reload(flashing saved: String? = nil) {
    reloadTask?.cancel()
    isLoading = true
    projectDirectory.refreshCreatedProjects()
    let known = projectDirectory.projects(for: "")
    let worker = Task.detached(priority: .userInitiated) { [store, meetingStore, baseIgnores] in
      DictionaryProjectIndex.read(store: store, meetings: meetingStore, ignores: baseIgnores, known: known)
    }
    reloadTask = Task { [weak self] in
      let snapshot = await withTaskCancellationHandler { await worker.value } onCancel: { worker.cancel() }
      guard !Task.isCancelled, let self else { return }
      index = snapshot
      if let current = project {
        project = projects.first { DictionaryStore.projectKey($0) == DictionaryStore.projectKey(current) }
      }
      showSection()
      isLoading = false
      if writeErrorMessage == nil, let saved, words.contains(saved) { flash(saved) }
    }
  }

  private func showSection() {
    let section = index[project]
    words = section.words
    readErrorMessage = section.error
    harvest = section.harvest
  }

  func selectProject(_ name: String?) {
    let destination = projects.first { DictionaryStore.projectKey($0) == DictionaryStore.projectKey(name) }
    guard name == nil || destination != nil else { return }
    disarmDeletion()
    flashTask?.cancel()
    recentlySaved = nil
    writeErrorMessage = nil
    query = ""
    project = destination
    showSection()
  }

  func createProject(_ raw: String) {
    guard let name = DictionaryStore.project(raw) else { return }
    if !projects.contains(where: { DictionaryStore.projectKey($0) == DictionaryStore.projectKey(name) }) {
      projectDirectory.createProject(name)
      index.projects.insert(name, at: 0)
    }
    selectProject(name)
  }

  func move(_ selected: [String], to destination: String?) throws {
    guard !isLoading, readErrorMessage == nil else { throw DictionaryStore.Conflict() }
    do {
      try store.move(selected, from: project, to: destination, ifUnchanged: words)
    } catch {
      reload()
      throw error
    }
    selectProject(destination)
    reload(flashing: selected.first)
  }

  func dismissWriteError() {
    writeErrorMessage = nil
  }

  func armDeletion(_ word: String) {
    deleteArmTask?.cancel()
    armedDeletionWord = word
    deleteArmTask = Task { @MainActor in
      try? await Task.sleep(for: .seconds(5))
      guard !Task.isCancelled else { return }
      if armedDeletionWord == word {
        armedDeletionWord = nil
      }
    }
  }

  func disarmDeletion() {
    deleteArmTask?.cancel()
    deleteArmTask = nil
    armedDeletionWord = nil
  }

  /// 成功写入后才清空搜索和关闭表单。外部改动时回读并保留输入，供用户核对。
  func save(_ draft: DictionaryDraft, replacing original: String? = nil, harvest item: HarvestBoxItem? = nil) throws {
    guard !isLoading, readErrorMessage == nil else { throw DictionaryStore.Conflict() }
    guard draft.canSave, let first = draft.lines.first else { return }
    var updated = words
    if let original {
      guard let index = updated.firstIndex(of: original) else { throw CocoaError(.fileNoSuchFile) }
      updated[index] = first
    } else {
      updated.insert(contentsOf: draft.lines, at: 0)
    }
    do {
      try editingStore.save(updated, ifUnchanged: words)
    } catch {
      reload()
      throw error
    }
    writeErrorMessage = nil
    // 错写不作为别名传给模型。原候选转入可恢复的忽略表，不改历史纪要。
    if let item, let entry = DictionaryEntry.parse(first),
      Set(item.forms).isDisjoint(with: entry.allSpokenForms)
    {
      do { try harvestIgnoreStore.ignoreAll(item.forms) }
      catch { writeErrorMessage = "词条已保存，原候选未能收起。\(error.localizedDescription)" }
    }
    disarmDeletion()
    words = updated
    query = ""
    reload(flashing: first)
  }

  func confirmRemove(_ word: String) {
    confirmRemove([word])
  }

  func confirmRemove(_ selected: [String]) {
    disarmDeletion()
    let removing = Set(selected)
    persist(words.filter { !removing.contains($0) }, flashing: nil)
  }

  private func existingWord(matching candidate: String) -> String? {
    let candidateCanonical = DictionaryEntry.parse(candidate)?.canonical ?? candidate
    return words.first { line in
      let canonical = DictionaryEntry.parse(line)?.canonical ?? line
      return canonical.caseInsensitiveCompare(candidateCanonical) == .orderedSame
    }
  }

  private func persist(_ candidate: [String], flashing saved: String?) {
    guard !isLoading, readErrorMessage == nil else { return }
    do {
      try editingStore.save(candidate, ifUnchanged: words)
      writeErrorMessage = nil
    } catch {
      writeErrorMessage = "写入词典文件失败：\(error.localizedDescription)"
    }
    // 成功要回读(拿到去重后的真身),失败更要回读(把界面拉回文件的真实状态)。
    // 读成功不得清写失败:否则横幅一闪即灭,用户以为存上了。
    reload(flashing: saved)
  }

  private func flash(_ word: String) {
    flashTask?.cancel()
    recentlySaved = word
    flashTask = Task { [weak self] in
      try? await Task.sleep(for: .seconds(SavedFlashLabel.flashDuration))
      guard !Task.isCancelled else { return }
      self?.recentlySaved = nil
    }
  }

  // MARK: - 收割箱(08-17 #4)

  /// 「并入…」菜单可选的主体清单(词表现有条目的主体名,保序)。
  var mergeTargets: [String] {
    words.compactMap { DictionaryEntry.parse($0)?.canonical }
  }

  /// 刷新依然读取外部编辑，但在后台完成。
  func reloadHarvest() { reload() }

  func harvestAcceptAll(_ candidates: [String]) {
    let additions = candidates.filter { existingWord(matching: $0) == nil }
    guard !additions.isEmpty else { return }
    persist(additions + words, flashing: nil)
  }

  func harvestIgnoreAll(_ candidates: [String]) {
    guard !isLoading, readErrorMessage == nil else { return }
    do {
      try harvestIgnoreStore.ignoreAll(candidates)
      writeErrorMessage = nil
    } catch {
      writeErrorMessage = "写入收割忽略表失败：\(error.localizedDescription)"
    }
    reloadHarvest()
  }

  /// 把候选词面追加为某现有主体的称呼:走 DictionaryStore 既有行语法保存通道。
  func harvestMerge(_ word: String, into canonical: String) {
    guard
      let index = words.firstIndex(where: {
        DictionaryEntry.parse($0)?.canonical == canonical
      })
    else {
      return
    }
    guard let merged = DictionarySettingsView.mergedLine(words[index], adding: word) else {
      // 词面已是该条目的词面:不写盘,收割箱刷新后它自然退箱。
      reloadHarvest()
      return
    }
    var updated = words
    updated[index] = merged
    persist(updated, flashing: merged)
  }

  /// 把候选词面立为新主体(纯词行),插在最前与手动加词一致。
  func harvestAddNewSubject(_ word: String) {
    guard existingWord(matching: word) == nil else {
      reloadHarvest()
      return
    }
    persist([word] + words, flashing: word)
  }

  /// 忽略:进忽略表,不碰词典,也不回写任何会议的 minutes.json。
  func harvestIgnore(_ forms: [String]) {
    guard !isLoading, readErrorMessage == nil else { return }
    do {
      try harvestIgnoreStore.ignoreAll(forms)
      writeErrorMessage = nil
    } catch {
      writeErrorMessage = "写入收割忽略表失败：\(error.localizedDescription)"
    }
    reloadHarvest()
  }

  /// 从忽略表删掉这个候选的全部写法。不改词典，也不改任何 minutes.json。
  func harvestRestore(_ forms: [String]) {
    guard !isLoading, readErrorMessage == nil else { return }
    do {
      try harvestIgnoreStore.removeAll(forms)
      writeErrorMessage = nil
    } catch {
      writeErrorMessage = "写入收割忽略表失败：\(error.localizedDescription)"
    }
    reloadHarvest()
  }
}

private struct DictionarySelectionCheckbox: View {
  let title: String
  let isSelected: Bool
  var isMixed = false
  var showsTitle = true
  let action: () -> Void

  var body: some View {
    Button(action: action) {
      HStack(spacing: Tokens.V1.Space.xs) {
        ZStack {
          RoundedRectangle(cornerRadius: Tokens.V1.Radius.xs)
            .fill(isSelected || isMixed ? Tokens.V1.Color.accent : Tokens.V1.Color.raised)
            .overlay {
              RoundedRectangle(cornerRadius: Tokens.V1.Radius.xs)
                .strokeBorder(
                  Tokens.V1.Color.controlRule, lineWidth: Tokens.V1.Size.controlRuleWidth)
            }
          if isSelected || isMixed {
            Image(systemName: isMixed ? "minus" : "checkmark")
              .font(.system(size: Tokens.V1.Space.sm - Tokens.V1.Space.s3xs, weight: .bold))
              .foregroundStyle(Tokens.V1.Color.accentInk)
          }
        }
        .frame(width: Tokens.V1.Size.checkBox, height: Tokens.V1.Size.checkBox)
        if showsTitle { Text(title).font(Tokens.V1.Text.meta.font) }
      }
      .foregroundStyle(Tokens.V1.Color.ink2)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .fixedSize()
    .accessibilityLabel(title)
    .accessibilityValue(isMixed ? "部分选中" : isSelected ? "已选中" : "未选中")
    .accessibilityAddTraits(isSelected ? [.isSelected] : [])
  }
}

private struct DictionaryRegionSurface: ViewModifier {
  func body(content: Content) -> some View {
    content
      .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
      .background(Tokens.V1.Color.raised)
      .clipShape(RoundedRectangle(cornerRadius: Tokens.V1.Radius.lg))
      .overlay {
        RoundedRectangle(cornerRadius: Tokens.V1.Radius.lg)
          .strokeBorder(Tokens.V1.Color.rule, lineWidth: Tokens.V1.Size.controlRuleWidth)
      }
  }
}
