import FishMeetingCore
import SwiftUI

struct InsightSettings: View {
  @ObservedObject var store: ProviderSettingsStore
  @AppStorage("FishMeeting.liveImages") private var images = false
  @AppStorage("FishMeeting.visionChannel") private var channel = ""
  @AppStorage("FishMeeting.visionModel") private var model = ""
  @AppStorage("FishMeeting.writingStyle") private var style = "自动"
  @AppStorage("FishMeeting.writingInstructions") private var instructions = ""

  private var visionOptions: [(String, String)] {
    var options = [("", "跟随当前纪要模型")]
    for provider in store.channelsSupporting(role: .minutesLLM) {
      for name in provider.availableModels where !name.isEmpty {
        options.append((provider.id + "\n" + name, provider.name + " · " + name))
      }
    }
    return options
  }

  private var vision: Binding<String> {
    Binding(get: { channel.isEmpty ? "" : channel + "\n" + model }, set: { value in
      let pair = value.split(separator: "\n", maxSplits: 1)
      model = pair.count == 2 ? String(pair[1]) : ""
      channel = pair.first.map(String.init) ?? ""
    })
  }

  var body: some View {
    SettingsFormGroup("纪要助手", hint: "写作偏好用于会中整理和会后纪要。标签将根据内容生成，优先沿用项目已有用词。") {
      SettingsFormRow("写作风格", isFirst: true) {
        ChoiceGrid(label: "写作风格", selection: $style,
          options: ["自动", "决策简报", "课程笔记", "项目复盘"].map { ($0, $0) }).frame(width: 345)
      }
      VStack(alignment: .leading, spacing: 8) {
        Text("补充要求").fontWeight(.medium)
        TextField("例如，按议题对比备选方案，列出关键数字和下一步。", text: $instructions, axis: .vertical)
          .lineLimit(3...6).textFieldStyle(.roundedBorder)
          .onChange(of: instructions) { _, value in
            if value.count > 1200 { instructions = String(value.prefix(1200)) }
          }
      }.padding(.horizontal, 16).padding(.bottom, 12)
      SettingsFormRow("会中结合截图", labelDetail: "开启后，整理时会把新增会议截图发送给看图模型。") {
        Toggle("会中结合截图", isOn: $images).labelsHidden().toggleStyle(.switch)
      }
      SettingsFormRow("看图模型", labelDetail: "单独指定时，会多一次或多批图像分析调用，按服务商计费。") {
        VStack(alignment: .trailing) {
          ChoiceList(label: "请选择可用模型", selection: vision, options: visionOptions).frame(width: 260)
          if !visionOptions.contains(where: { $0.0 == vision.wrappedValue }) {
            Text("模型已不可用，请重新选择").font(.caption).foregroundStyle(.orange)
          }
        }
      }
    }
  }
}
