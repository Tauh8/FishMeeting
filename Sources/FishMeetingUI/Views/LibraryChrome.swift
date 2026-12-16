import AppKit
import FishMeetingCore
import SwiftUI
import UniformTypeIdentifiers

// 2026-08-20 批3 拆分:自 MeetingLibraryView.swift 按 MARK 边界机械迁出,零行为变更。
/// 跨页签 ⏱ 跳转后的临时回程。调用点无条件实例化,`trail == nil` 整条不存在。
public struct LibraryReturnTrailBanner: View {
  public let trail: LibraryReturnTrail?
  public let onBack: () -> Void
  public let onDismiss: () -> Void

  public init(
    trail: LibraryReturnTrail?,
    onBack: @escaping () -> Void,
    onDismiss: @escaping () -> Void
  ) {
    self.trail = trail
    self.onBack = onBack
    self.onDismiss = onDismiss
  }

  @ViewBuilder
  public var body: some View {
    if let trail {
      HStack(spacing: Tokens.Spacing.xs) {
        Button(action: onBack) {
          HStack(spacing: Tokens.Spacing.xxs) {
            Image(systemName: "chevron.left")
              .accessibilityHidden(true)
            Text("回到 \(trail.sourceTab.title)")
          }
        }
        .buttonStyle(.textAction)
        .runtimeAccessibilityIdentifier("library.return-trail.back")
        Spacer(minLength: 0)
        Button(action: onDismiss) {
          Image(systemName: "xmark")
            .font(.system(size: Tokens.FontSize.micro, weight: .bold))
        }
        .buttonStyle(.iconHover)
        .accessibilityLabel("关闭回程提示")
        .runtimeAccessibilityIdentifier("library.return-trail.dismiss")
      }
      .font(.system(size: Tokens.FontSize.uiEmphasis, weight: .semibold))
      .foregroundStyle(Tokens.Color.acDeep)
      .padding(.horizontal, Tokens.Spacing.lg)
      .padding(.vertical, Tokens.Spacing.xs)
      .background(Tokens.Color.acSoft)
      .overlay(alignment: .bottom) { Divider() }
      .runtimeAccessibilityIdentifier("library.return-trail")
    }
  }
}

public struct ActionItemsCopyButton: View {
  private let text: String?
  private let pasteboard: NSPasteboard
  private let fillsWidth: Bool
  private let onCopy: () -> Void

  /// `fillsWidth`:按钮底板撑满给它的宽度。必须撑在标签里——按钮样式按标签量尺寸,
  /// 在按钮外面加 `.frame(maxWidth: .infinity)` 只是把一颗窄按钮摆在中间。
  public init(
    text: String?,
    pasteboard: NSPasteboard = .general,
    fillsWidth: Bool = false,
    onCopy: @escaping () -> Void = {}
  ) {
    self.text = text
    self.pasteboard = pasteboard
    self.fillsWidth = fillsWidth
    self.onCopy = onCopy
  }

  public var body: some View {
    Button {
      _ = copy()
    } label: {
      Label("复制行动清单", systemImage: "doc.on.doc")
        .labelStyle(.titleAndIcon)
        .frame(maxWidth: fillsWidth ? .infinity : nil)
    }
    .disabled(!isEnabled)
    .runtimeAccessibilityIdentifier("library.copy-actions")
  }

  public var isEnabled: Bool {
    text != nil
  }

  @discardableResult
  public func copy() -> Bool {
    guard let text else { return false }
    pasteboard.clearContents()
    let didCopy = pasteboard.setString(text, forType: .string)
    if didCopy {
      onCopy()
    }
    return didCopy
  }
}

// MARK: - 导入录音表单

struct ImportRecordingForm: View {
  @ObservedObject var model: MeetingLibraryModel
  let sheet: MeetingLibraryModel.ImportSheetState
  var initialProject = ""
  @AppStorage(ExternalRecordingImport.Method.preference) private var preferredMethod: ExternalRecordingImport.Method = .file
  @State private var method = ExternalRecordingImport.Method.file
  @State private var title = ""
  @State private var project = ""
  @State private var startedAt = Date()

  private var projects: [String] {
    Array(Set(model.meetings.compactMap(\.project).filter { !$0.isEmpty })).sorted()
  }

  var body: some View {
    VStack(alignment: .leading, spacing: Tokens.Spacing.md) {
      Label("导入录音", systemImage: "waveform.badge.plus")
        .font(.system(size: Tokens.FontSize.headline, weight: .semibold))
      let info = sheet.probe
      let seconds = max(1, Int(info.durationSeconds.rounded()))
      let duration = String(format: "%02d:%02d:%02d", seconds / 3600, seconds / 60 % 60, seconds % 60)
      Text("\(info.audioFormat)  ·  \(duration)  ·  \(ByteCountFormatter.string(fromByteCount: info.fileSizeBytes, countStyle: .file))")
        .foregroundStyle(.secondary).monospacedDigit()
      Divider()
      Grid(alignment: .leading, horizontalSpacing: 18, verticalSpacing: 14) {
        GridRow {
          Text("会议标题")
          TextField(sheet.suggestedTitle, text: $title)
            .help("留空时暂用文件名，生成纪要后由 AI 命名")
        }
        GridRow {
          Text("所属项目")
          HStack {
            TextField("输入项目名称，可留空", text: $project)
            if !projects.isEmpty {
              ChoiceList(label: "已有项目", selection: $project,
                         options: projects.map { ($0, $0) }).frame(width: 128)
            }
          }
        }
        GridRow {
          Text("开始时间")
          DatePicker("开始时间", selection: $startedAt).labelsHidden()
        }
      }
      .textFieldStyle(.roundedBorder)
      .controlSize(.large)
      VStack(alignment: .leading, spacing: 6) {
        RecordingMethodTabs(method: $method)
        if method == .file && seconds >= 18000 {
          Text("录音时长需小于 5 小时，请分段导入或切换到流式识别。")
            .foregroundStyle(Tokens.V1.Color.warn)
        } else {
          Text(method == .file
               ? "确认后将音轨直接提交给火山引擎，后台等待识别结果。按账号额度和费率计费。"
               : "确认后仅发送音轨，按原速转写，预计用时 \(duration)。按火山引擎账号额度和费率计费。")
            .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        Text("完成后存为新会议，可回听、命名说话人和生成纪要。")
          .foregroundStyle(.secondary)
      }
      .padding(14)
      .frame(maxWidth: .infinity, alignment: .leading)
      .insetPanel()
      HStack {
        Spacer()
        Button("取消") { model.pendingImportSheet = nil }
          .buttonStyle(.textAction)
          .keyboardShortcut(.cancelAction)
        Button("导入并转写") {
          model.confirmImport(title: title, project: project, startedAt: startedAt, method: method)
        }
        .keyboardShortcut(.defaultAction)
        .buttonStyle(.toolbarPillAccent)
        .disabled(model.isImporting || (method == .file && seconds >= 18000))
      }
    }
    .padding(Tokens.Spacing.lg)
    .frame(width: 496)
    .onAppear {
      project = initialProject
      method = preferredMethod
      startedAt = Date().addingTimeInterval(-sheet.probe.durationSeconds)
    }
  }
}

struct RecordingImportProgress: View {
  @ObservedObject var model: MeetingLibraryModel
  @State private var confirmCancellation = false

  var body: some View {
    VStack(spacing: 6) {
      HStack {
        switch model.importProgress {
        case .uploading: Text("正在上传音轨…")
        case .recognizing: Text("豆包正在识别录音…")
        case .saving: Text("正在保存转写…")
        case .streaming(let value): Text("流式转写中  \(Int(value * 100))%").monospacedDigit()
        case nil: Text("正在准备录音…")
        }
        Spacer()
        Button("取消导入") { confirmCancellation = true }.buttonStyle(.textAction)
      }
      if case .streaming(let value) = model.importProgress {
        ProgressView(value: value).progressViewStyle(.linear)
      } else {
        ProgressView().progressViewStyle(.linear)
      }
    }
    .confirmationDialog("取消本次导入？", isPresented: $confirmCancellation, titleVisibility: .visible) {
      Button("取消导入", role: .destructive) { model.cancelImport() }
      Button("继续转写", role: .cancel) {}
    } message: {
      Text("取消后不会保存本次进度，原文件不变。已提交的云端任务可能继续处理并计费。")
    }
  }
}
