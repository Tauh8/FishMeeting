import FishMeetingCore
import SwiftUI

struct MeetingQASettingsCard: View {
  @AppStorage(MeetingQASettings.defaultsKey) private var enabled = true
  @AppStorage(AssistantPreference.proactive) private var proactive = false
  @AppStorage(AssistantPreference.memory) private var memory = false
  @AppStorage(AssistantPreference.profile) private var profile = ""

  var body: some View {
    SettingsFormGroup("会议助手", hint: "按 ⌘J 随时提问。点名时的自动建议可在「点名提醒」中单独开启。") {
      AssistantSetting(title: "会议助手", detail: "会中右栏与会议详情", value: $enabled)
        .runtimeAccessibilityIdentifier("settings.meeting-qa")
      if enabled {
        Divider()
        AssistantSetting(title: "主动检查", detail: "有新发言时，最多每两分钟交给模型检查一次分歧、风险与遗漏待办。按模型用量收费。", value: $proactive)
        Divider()
        AssistantSetting(title: "个人记忆", detail: "保存在这台 Mac 上。开启后随手动提问发给助手模型。", value: $memory)
        if memory || !profile.isEmpty {
          HStack {
            TextField("姓名、角色、常用术语和回答偏好", text: $profile, axis: .vertical)
              .lineLimit(2...5).textFieldStyle(.roundedBorder)
              .onChange(of: profile) { _, value in if value.count > 1000 { profile = String(value.prefix(1000)) } }
            Button("清空") { profile = "" }.disabled(profile.isEmpty)
          }.padding(12)
        }
      }
    }
    .runtimeAccessibilityIdentifier("settings.meeting-qa.card")
  }
}

/// 「模型与服务」中会议助手卡的一行。
struct MeetingQAWebSearchSettingsRow: View {
  @AppStorage(MeetingQASettings.webSearchDefaultsKey) private var enabled = false

  var body: some View {
    let title = "允许联网搜索"
    let detail = "问题里说「搜一下」「查一下」时才联网。"
    SettingsFormRow(title, labelDetail: detail) {
      Toggle(title, isOn: $enabled)
        .toggleStyle(.v1Switch)
        .labelsHidden()
        .runtimeAccessibilityIdentifier("settings.meeting-qa.web-search")
    }
    .runtimeAccessibilityIdentifier("settings.meeting-qa.web-search.row", probeLabel: "\(title)\n\(detail)")
  }
}
