import FishMeetingCore
import SwiftUI

/// Language and image consent are independent. Keep the send choice visible
/// with either language, including when only a missing English copy is retried.
struct MinutesGenerationSheet: View {
  let item: MeetingLibraryItem
  let usesPlan: Bool
  var englishRetry = false
  var pendingCount = 0
  var goNaming: (() -> Void)?
  let generate: (MinutesGenerationScope, Bool) -> Void

  @Environment(\.dismiss) private var dismiss
  @State private var scope = MinutesGenerationScope.chineseOnly
  @State private var includeSlides = true

  private var sendsImages: Bool { item.hasMinutesSlides && includeSlides }

  var body: some View {
    VStack(alignment: .leading, spacing: 18) {
      HStack(spacing: 12) {
        Image(systemName: sendsImages ? "photo.on.rectangle.angled" : "doc.text")
          .font(.system(size: 19, weight: .medium))
          .foregroundStyle(Tokens.V1.Color.accent)
          .frame(width: 40, height: 40)
          .background(Tokens.V1.Color.accent.opacity(0.10), in: RoundedRectangle(cornerRadius: 12))
        VStack(alignment: .leading, spacing: 3) {
          Text(englishRetry ? "重新生成英文纪要" : "生成纪要").font(.title3.bold())
          Text(item.title).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
        }
      }
      if !englishRetry {
        HStack {
          Text("纪要语言").fontWeight(.medium)
          Spacer()
          Picker("纪要语言", selection: $scope) {
            Text("中文").tag(MinutesGenerationScope.chineseOnly)
            Text("中英双语").tag(MinutesGenerationScope.bilingual)
          }.labelsHidden().pickerStyle(.segmented).fixedSize()
        }
      }
      if item.hasMinutesSlides {
        Toggle(isOn: $includeSlides) {
          Text("包含会议截图").fontWeight(.medium).frame(maxWidth: .infinity, alignment: .leading)
        }
        .toggleStyle(.switch)
        .accessibilityIdentifier("minutes.include-slides")
      }
      if let goNaming, pendingCount > 0 {
        MinutesDialogNamingHint(pendingCount: pendingCount, onGoNaming: goNaming)
      }
      Divider()
      HStack(spacing: 10) {
        Text(usesPlan ? "使用 ChatGPT 计划用量" : "按所选模型计费")
          .font(.caption).foregroundStyle(.secondary)
        Spacer()
        Button("取消") { dismiss() }.keyboardShortcut(.cancelAction)
        Button("生成纪要") {
          dismiss()
          generate(scope, sendsImages)
        }
        .buttonStyle(.borderedProminent).keyboardShortcut(.defaultAction)
        .accessibilityIdentifier("minutes.generate")
      }
    }
    .padding(24).frame(width: 438)
  }
}
