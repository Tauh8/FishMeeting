import AppKit
import FishMeetingCore
import SwiftUI

extension Notification.Name {
  static let readerQuestion = Notification.Name("FishMeeting.readerQuestion")
}

struct ReaderLoadKey: Equatable {
  let id: String
  let revision: Int
  let load: Int
  let fingerprint: String?

  @MainActor init(_ item: MeetingLibraryItem, model: MeetingLibraryModel) {
    id = item.id
    revision = model.transcriptContextRevision
    load = model.artifactLoadRevision
    fingerprint = item.transcriptFingerprint
  }
}

extension View {
  func readerMeasure() -> some View {
    frame(maxWidth: 984, alignment: .leading).padding(.horizontal, 42)
      .frame(maxWidth: .infinity)
  }
}

extension MeetingLibraryView {
  @ViewBuilder
  func withTasks<Content: View>(_ item: MeetingLibraryItem, @ViewBuilder content: @escaping ([ReaderTask]) -> Content) -> some View {
    if let todoPage {
      ReaderTasks(model: todoPage, meeting: item.meetingID, content: content)
    } else {
      let rows = (model.onePager(for: item)?.actionItems ?? []).map {
        ReaderTask(id: $0.id, text: $0.text, owner: ReaderTask.field($0.owner),
                   due: ReaderTask.field($0.deadline), added: item.completedActionItems.contains($0.completionKey))
      }
      content(rows)
    }
  }

  func prepareReader(_ item: MeetingLibraryItem) async {
    readerSources = nil
    phrasePlayer.reset()
    guard let snapshot = model.artifactCache[item.id]?.transcript else { return }
    let directory = item.paths.directory
    let sources = await Task.detached(priority: .userInitiated) { MinutesSources(snapshot, directory: directory) }.value
    guard !Task.isCancelled, item.id == model.selectedItem?.id else { return }
    readerSources = sources
    if item.hasAudio {
      let id = item.id + "#" + (item.transcriptFingerprint ?? "")
      await phrasePlayer.prepare(id: id, paths: item.paths, snapshot: snapshot)
    }
  }

  func readerActions(_ item: MeetingLibraryItem) -> ReaderActions {
    let id = item.id + "#" + (item.transcriptFingerprint ?? "")
    return ReaderActions(sources: readerSources?.directory == item.paths.directory ? readerSources : nil,
      jump: model.jumpToTranscript,
      ask: assistantEnabled ? { quote, time in askReader(item, quote: quote, time: time) } : nil,
      tasks: { readerPanel = .actions },
      playback: phrasePlayer.interaction(id: id, paths: item.paths))
  }

  func askReader(_ item: MeetingLibraryItem, quote: String, time: Double?) {
    guard assistantEnabled else { return }
    let controller = MeetingQAControllerRegistry.shared.controller(for: item.paths.directory)
    controller.followUpHint = nil
    controller.quotedPassage = String(quote.prefix(700))
    controller.focusTime = time
    readerPanel = .assistant
    controller.requestFocus()
  }

  func toggleReader(_ panel: MinutesPanel) {
    readerPanel = readerPanel == panel ? nil : panel
    if readerPanel != nil { showsSpeakerNaming = false }
  }

  @ViewBuilder
  func readerSidebar(_ item: MeetingLibraryItem) -> some View {
    let directory = item.paths.directory
    let actions = readerActions(item)
    VStack(spacing: 0) {
      HStack {
        Label(readerPanel == .assistant ? "会议助手" : "本场待办",
              systemImage: readerPanel == .assistant ? "sparkles" : "checkmark.circle")
          .font(.system(size: 16, weight: .semibold))
        Spacer()
        if readerPanel == .assistant, let sources = actions.sources {
          Button("新问题") {
            MeetingQAControllerRegistry.shared.controller(for: directory).reset(snapshot: sources.snapshot)
          }.buttonStyle(.borderless)
        }
        Button { readerPanel = nil } label: {
          Image(systemName: "xmark").frame(width: 24, height: 24)
        }.buttonStyle(.plain).help("关闭侧栏").accessibilityLabel("关闭侧栏")
      }.padding(.horizontal, 16).frame(height: 50)
      Divider()
      if readerPanel == .assistant {
        if let settings = AssistantRuntime.shared.settings, let sources = actions.sources {
          let snapshot = sources.snapshot
          let host = MeetingQAHost(settings: settings, meetingDirectory: directory,
            meetingElapsed: { snapshot.meetingElapsed }, onOpenMeeting: { url in
              AssistantRuntime.shared.coordinator?.openLibrary(focus: url)
            })
          MeetingQAPaneView(controller: MeetingQAControllerRegistry.shared.controller(for: directory),
            snapshot: { snapshot }, host: host, onJumpToTranscript: model.jumpToTranscript, archive: sources)
            .environment(\.recordingInteraction, actions.playback)
            .id(directory)
        } else if model.isArtifactsLoading(for: item) {
          ProgressView().frame(maxHeight: .infinity)
        } else {
          Button("查看转写") { model.tab = .transcript; readerPanel = nil }.frame(maxHeight: .infinity)
        }
      } else if let todoPage {
        MeetingCandidateRailSwitch(page: todoPage, meetingID: item.meetingID, onJump: model.jumpToTranscript) {
          readerTasksRail(item)
        }
      } else {
        readerTasksRail(item)
      }
    }.frame(maxHeight: .infinity, alignment: .top)
  }

  @ViewBuilder private func readerTasksRail(_ item: MeetingLibraryItem) -> some View {
    if model.actionItemCount(for: item) == 0 && (todoPage?.candidateRows.isEmpty ?? true)
        && (todoPage?.legacyHits.isEmpty ?? true) && (todoPage?.candidateQuestions.isEmpty ?? true) {
      Text("暂无待办").foregroundStyle(.secondary).frame(maxHeight: .infinity)
    } else {
      meetingActionRail(item)
    }
  }

  func readerEmpty(_ item: MeetingLibraryItem) -> some View {
    VStack(spacing: 16) {
      Image(systemName: "doc.text").font(.system(size: 30)).foregroundStyle(.secondary)
      Text("还没有会议纪要").font(.title3.bold())
      if model.canGenerateMinutes(for: item) {
        Button("生成纪要") { model.pendingMinutesGeneration = item }.buttonStyle(.borderedProminent)
      } else if item.hasAudio {
        Button("查看转写") { model.tab = .transcript }
      }
    }.frame(maxWidth: .infinity, maxHeight: .infinity)
  }

  var readerCopyTab: MeetingDetailTab {
    model.tab == .onePage && model.showsFormalMinutes ? .minutes : model.tab
  }
  var copyTitle: String {
    switch readerCopyTab {
    case .onePage, .minutes: "复制纪要"
    case .transcript: "复制转写"
    case .inMeeting: "复制记录"
    }
  }

  func readerCopy(_ item: MeetingLibraryItem) {
    guard let text = model.textForCopy(for: item, tab: readerCopyTab) else { return }
    NSPasteboard.general.clearContents()
    if NSPasteboard.general.setString(text, forType: .string) { model.reportCopySuccess("已复制") }
  }

  func readerExport(_ item: MeetingLibraryItem) -> some View {
    Menu {
      if model.hasFormalMinutesView(for: item) {
        Button("正式稿预览…") {
          model.tab = .onePage; model.showsFormalMinutes = true
          model.minutesRevisionID = nil
        }
        if let doc = model.artifacts(for: item).structuredMinutes {
          Button("导出图文纪要…") { exportDocument(item, illustrated: doc) }.disabled(readerExportBusy)
        }
        Button("导出 Markdown…") { exportDocument(item, illustrated: nil) }
        Divider()
      }
      Button(copyTitle) { readerCopy(item) }
      Button("复制行动清单") {
        guard let text = model.actionItemsCopyText(for: item) else { return }
        NSPasteboard.general.clearContents()
        if NSPasteboard.general.setString(text, forType: .string) { model.reportCopySuccess("已复制行动清单") }
      }.disabled(model.actionItemCount(for: item) == 0)
      exportMeetingPackageMenu(item)
    } label: {
      Label(readerExportBusy ? "正在导出" : "导出", systemImage: "square.and.arrow.up")
    }.menuIndicator(.hidden).menuStyle(.borderlessButton).fixedSize()
  }

  private func exportDocument(_ item: MeetingLibraryItem, illustrated: MeetingMinutesDocument?) {
    let panel = NSSavePanel()
    panel.nameFieldStringValue = item.title.replacingOccurrences(of: "/", with: "-") + (illustrated == nil ? ".md" : ".html")
    guard panel.runModal() == .OK, let url = panel.url else { return }
    let plain = model.textForCopy(for: item, tab: .minutes)
    readerExportStatus = ""
    readerExportBusy = true
    Task {
      defer { readerExportBusy = false }
      do {
        try await Task.detached(priority: .userInitiated) {
          if let illustrated {
            try IllustratedMinutes.export(document: illustrated, title: item.title, folder: item.paths.directory, to: url)
          } else if let plain {
            try Data(plain.utf8).write(to: url, options: .atomic)
          } else { throw CocoaError(.fileReadNoSuchFile) }
        }.value
        if model.selectedItem?.id == item.id { model.reportCopySuccess("已导出") }
      } catch {
        if model.selectedItem?.id == item.id { readerExportStatus = "导出失败，请检查保存位置" }
      }
    }
  }

  @ViewBuilder func readerSheetBody(_ sheet: ReaderSheet, _ item: MeetingLibraryItem) -> some View {
    switch sheet {
    case .versions:
      MinutesComparison(item: item, history: model.minutesRevisions, sources: readerActions(item).sources,
        document: model.artifacts(for: item).structuredMinutes, onRead: { revision in
          readerSheet = nil
          model.tab = .onePage
          model.showsFormalMinutes = true
          model.minutesVariant = .chinese
          model.minutesRevisionID = revision
        }, onGenerate: model.canGenerateMinutes(for: item) ? {
          readerSheet = nil
          Task { @MainActor in await Task.yield(); model.pendingMinutesGeneration = item }
        } : nil, jump: { seconds in readerSheet = nil; model.jumpToTranscript(seconds) })
    case .template:
      if let project = item.project { ProjectMinutesTemplate(project: project) }
    case .log:
      VStack {
        MeetingEventLog(entries: MeetingLogEntry.entries(for: item))
        Button("完成") { readerSheet = nil }.keyboardShortcut(.cancelAction)
      }.padding(18).frame(width: 620)
    }
  }
}
