import FishMeetingCore
import SwiftUI

/// The UI and the worker use the same defaults and decoding, without storing credentials here.
@propertyWrapper
struct SpeechPreferences<Value: DoubaoSpeechOptions>: DynamicProperty {
  @AppStorage private var bytes: Data

  init() {
    _bytes = AppStorage(wrappedValue: Data(), Value.preferenceKey)
  }

  var wrappedValue: Value {
    get { Value.decode(bytes) }
    nonmutating set {
      if let encoded = try? JSONEncoder().encode(newValue) { bytes = encoded }
    }
  }

  var projectedValue: Binding<Value> {
    Binding(get: { wrappedValue }, set: { wrappedValue = $0 })
  }
}

enum DoubaoService: String, CaseIterable {
  case realtime, file, speech

  // All three services are enabled from the same project-scoped list in the new console.
  static let activationURL = URL(string: "https://console.volcengine.com/speech/new/setting/activate?projectName=default")!
  static let keysURL = URL(string: "https://console.volcengine.com/speech/new/setting/apikeys?projectName=default")!
  static let voicesURL = URL(string: "https://docs.volcengine.com/docs/doubao-voice/voice-list-3-0-1?lang=zh")!
  static let consoleGuide = URL(string: "https://docs.volcengine.com/docs/doubao-voice/console-guidance?lang=zh")!

  var title: String {
    switch self {
    case .realtime: "豆包流式语音识别 2.0"
    case .file: "豆包录音文件识别 2.0"
    case .speech: "豆包语音合成 3.0"
    }
  }

  var symbol: String {
    switch self {
    case .realtime: "waveform"
    case .file: "doc.badge.arrow.up"
    case .speech: "speaker.wave.2"
    }
  }

  var guide: String {
    switch self {
    case .realtime: "将转写引擎设为「豆包实时转写 2.0」，保存语音密钥。下次开会时，确认首页显示所选档位。"
    case .file: "选择录音文件识别标准版，保存语音密钥后点「检查文件识别权限」。检查不会上传录音。"
    case .speech: "在本页单独保存语音密钥，选用 3.0 音色并点「试听」。试听和朗读都会调用合成服务。"
    }
  }

  var documentation: URL {
    let path = switch self {
    case .realtime: "real-time-speech-recognition"
    case .file: "task-submission-http-1"
    case .speech: "seed-tts-3-0-http-streaming"
    }
    return URL(string: "https://docs.volcengine.com/docs/doubao-voice/\(path)?lang=zh")!
  }
}

struct DoubaoGuide: View {
  let service: DoubaoService
  @State private var expanded = false
  @Environment(\.openURL) private var openURL

  var body: some View {
    VStack(alignment: .leading, spacing: 12) {
      HStack(spacing: 11) {
        Image(systemName: service.symbol)
          .font(.system(size: 18, weight: .semibold)).foregroundStyle(FishStyle.wordmark)
          .frame(width: 38, height: 38)
          .background(Tokens.V1.Color.raised, in: RoundedRectangle(cornerRadius: 12))
          .accessibilityHidden(true)
        VStack(alignment: .leading, spacing: 4) {
          Text(service.title).font(.system(size: 16, weight: .semibold)).foregroundStyle(Tokens.V1.Color.ink)
          Text("火山引擎 · 豆包语音 → 开通管理")
            .font(.system(size: 12)).foregroundStyle(Tokens.V1.Color.ink2)
        }
        Spacer(minLength: 0)
        Button { openURL(DoubaoService.activationURL) } label: {
          HStack(spacing: 5) {
            Text("前往开通")
            Image(systemName: "arrow.up.right").imageScale(.small)
          }
        }
        .buttonStyle(.v1Primary.height(32)).fixedSize()
        .help("打开火山引擎「开通管理」，在列表中找到\(service.title)")
        .runtimeAccessibilityIdentifier("settings.\(service.rawValue).activate")
      }
      HStack(spacing: 16) {
        Button { expanded.toggle() } label: {
          HStack(spacing: 5) {
            Text("配置指南")
            Image(systemName: expanded ? "chevron.up" : "chevron.down").imageScale(.small)
          }
        }
        .accessibilityValue(expanded ? "已展开" : "已收起")
        .runtimeAccessibilityIdentifier("settings.\(service.rawValue).guide")
        Spacer(minLength: 0)
        link("获取 API Key", DoubaoService.keysURL)
        link("参数文档", service.documentation)
      }
      .font(.system(size: 12, weight: .medium))
      .buttonStyle(.plain).foregroundStyle(Tokens.V1.Color.accent)
      if expanded {
        Divider()
        step(1, "点「前往开通」，在左上角确认项目（默认 default）。在列表中找到「\(service.title)」，核对计费和协议后按需开通。")
        step(2, "点「获取 API Key」，在同一项目中创建或复制豆包语音密钥。火山方舟的大模型密钥不能用于此处。")
        step(3, service.guide)
        link("查看火山引擎控制台图解", DoubaoService.consoleGuide)
          .buttonStyle(.plain).font(.callout).foregroundStyle(Tokens.V1.Color.accent)
          .padding(.leading, 30)
      }
    }
    .padding(16).frame(maxWidth: .infinity, alignment: .leading)
    .background(LinearGradient(colors: [Tokens.V1.Color.accent.opacity(0.09), Tokens.V1.Color.iris.opacity(0.06)],
                               startPoint: .topLeading, endPoint: .bottomTrailing),
                in: RoundedRectangle(cornerRadius: 16, style: .continuous))
  }

  private func step(_ number: Int, _ text: String) -> some View {
    HStack(alignment: .top, spacing: 10) {
      Text("\(number)").font(.system(size: 12, weight: .semibold))
        .foregroundStyle(Tokens.V1.Color.accent)
        .frame(width: 20, height: 20).background(Tokens.V1.Color.raised, in: Circle())
      Text(text).font(.system(size: 13)).lineSpacing(3)
        .foregroundStyle(Tokens.V1.Color.ink2).fixedSize(horizontal: false, vertical: true)
    }
  }

  private func link(_ title: String, _ url: URL) -> some View {
    Button { openURL(url) } label: {
      HStack(spacing: 3) {
        Text(title)
        Image(systemName: "arrow.up.right").imageScale(.small)
      }
    }.help(url.absoluteString)
  }
}

struct DoubaoLiveSettings: View {
  @SpeechPreferences private var options: DoubaoLiveOptions

  private var delayNote: String {
    switch options.delay {
    case .low: "快速出字，暂不支持区分说话人"
    case .medium: "兼顾响应速度和准确率"
    case .high: "准确度优先，适合会议记录"
    }
  }

  var body: some View {
    SettingsFormGroup("识别参数", hint: "自动保存，从下一场会议开始生效。") {
      SettingsFormRow("识别档位", labelDetail: delayNote, isFirst: true) {
        V1SegmentedPicker("识别档位", selection: $options.delay, options: [
          .init(.low, "low"), .init(.medium, "medium"), .init(.high, "high")
        ]).help("delay")
      }
      SilenceRow(milliseconds: $options.silenceMS, minimum: 100)
      SettingsFormRow("音频采样率", labelDetail: "单声道 PCM，推荐 16 kHz") {
        V1SegmentedPicker("音频采样率", selection: $options.rate,
          options: DoubaoLiveOptions.Rate.allCases.map { .init($0, "\($0.rawValue / 1000) kHz") })
          .help("rate")
      }
      SpeechProcessingRows(text: $options.text, supportsSpeakers: options.supportsSpeakers)
      SpeechToggle(title: "字词时间戳", detail: "记录每个词在音频中的起止时间",
                   parameter: "show_words_timestamps", value: $options.wordTimestamps)
    } accessory: {
      Button("恢复默认") { options = .init() }
        .buttonStyle(.v1Quiet).disabled(options == .init())
        .help("恢复 high 档、800 ms、16 kHz 及全部文本处理开关，保留密钥")
    }
  }
}

struct DoubaoFileSettings: View {
  @SpeechPreferences private var options: DoubaoFileOptions

  var body: some View {
    SettingsFormGroup("文件识别参数", hint: "自动保存，仅用于下一次录音文件识别。") {
      SettingsFormRow("分句方式", labelDetail: "保留每句话的时间，方便回放", isFirst: true) {
        V1SegmentedPicker("分句方式", selection: $options.splitOnSilence, options: [
          .init(false, "按语义"), .init(true, "按停顿")
        ])
      }
      if options.splitOnSilence {
        SilenceRow(milliseconds: $options.silenceMS, minimum: 300)
      }
      SpeechToggle(title: "自动检测语种", detail: "适用于不同语言的录音", parameter: "enable_auto_lang",
                   value: $options.detectLanguage)
      SpeechProcessingRows(text: $options.text, supportsSpeakers: true)
      if options.text.speakers {
        SettingsFormRow("说话人识别场景", labelDetail: "多人会议可选择会议模式") {
          V1SegmentedPicker("说话人识别场景", selection: $options.speakerMode, options: [
            .init(.automatic, "默认"), .init(.conversation, "日常对话"), .init(.meeting, "多人会议")
          ]).help("ssd_version · 日常对话 200，多人会议 300")
        }
      }
    } accessory: {
      Button("恢复默认") { options = .init() }.buttonStyle(.v1Quiet).disabled(options == .init())
        .help("恢复文件识别参数，保留密钥和导入方式")
    }
  }
}

private struct SilenceRow: View {
  @Binding var milliseconds: Int
  let minimum: Int

  var body: some View {
    SettingsFormRow("静音断句", labelDetail: "数值越小，停顿后越快断句") {
      Slider(value: Binding(get: { Double(milliseconds) }, set: { milliseconds = Int($0.rounded()) }),
             in: Double(minimum)...5000, step: 100)
        .frame(width: 140).accessibilityLabel("静音断句")
      Text("\(milliseconds) ms").monospacedDigit().frame(width: 64, alignment: .trailing)
      Stepper("调整毫秒数", value: $milliseconds, in: minimum...5000, step: 100).labelsHidden()
    }.help(minimum == 100 ? "silence_duration_ms" : "end_window_size")
  }
}

private struct SpeechProcessingRows: View {
  @Binding var text: DoubaoTextOptions
  let supportsSpeakers: Bool

  var body: some View {
    SpeechToggle(title: "区分说话人", detail: supportsSpeakers ? "按发言人标注，可在转写中改名" : "切回 medium 或 high 后恢复原设置",
      parameter: "enable_speaker_info",
      value: Binding(get: { supportsSpeakers && text.speakers }, set: { text.speakers = $0 }))
      .disabled(!supportsSpeakers)
    SpeechToggle(title: "自动标点", detail: "为句子补充逗号、句号等标点",
                 parameter: "enable_punc", value: $text.punctuation)
    SpeechToggle(title: "规范数字和日期", detail: "将口述的数字、金额和日期转换为书面格式",
                 parameter: "enable_itn", value: $text.normalizeNumbers)
    SpeechToggle(title: "去除口头禅和重复", detail: "保留原话时可关闭此项",
                 parameter: "enable_ddc", value: $text.removeFillers)
  }
}

struct SpeechToggle: View {
  let title: String
  let detail: String
  let parameter: String
  @Binding var value: Bool

  var body: some View {
    SettingsFormRow(title, labelDetail: detail) {
      Toggle(title, isOn: $value).labelsHidden().toggleStyle(.switch)
        .controlSize(.small).accessibilityLabel(title).help(parameter)
        .runtimeAccessibilityIdentifier("settings.doubao.\(parameter)")
    }
  }
}

/// Keep the preference and the one-off import decision visually identical.
struct RecordingMethodTabs: View {
  @Binding var method: ExternalRecordingImport.Method

  var body: some View {
    HStack(spacing: 8) {
      ForEach(ExternalRecordingImport.Method.allCases, id: \.self) { choice in
        let active = choice == method
        Button { method = choice } label: {
          HStack(spacing: 7) {
            Image(systemName: choice == .file ? "music.note.list" : "waveform")
              .font(.system(size: 16, weight: .medium))
              .frame(width: 23)
            VStack(alignment: .leading, spacing: 3) {
              Text(choice.label).font(.system(size: 13, weight: .semibold))
                .lineLimit(1).minimumScaleFactor(0.85)
              Text(choice == .file ? "豆包 · 后台处理" : "豆包 · 按原速转写")
                .lineLimit(1).minimumScaleFactor(0.85)
                .font(.system(size: 11)).foregroundStyle(Tokens.V1.Color.ink3)
            }
            Spacer(minLength: 0)
            Image(systemName: active ? "checkmark.circle.fill" : "circle")
              .font(.system(size: 14))
              .foregroundStyle(active ? Tokens.V1.Color.accent : Tokens.V1.Color.controlRule)
          }
          .padding(.horizontal, 12).padding(.vertical, 9)
          .foregroundStyle(active ? Tokens.V1.Color.accent : Tokens.V1.Color.ink2)
          .frame(maxWidth: .infinity, minHeight: 58)
          .background(active ? Tokens.V1.Color.accentSoft : Tokens.V1.Color.paper,
                      in: RoundedRectangle(cornerRadius: 12))
          .overlay(RoundedRectangle(cornerRadius: 12)
            .strokeBorder(active ? Tokens.V1.Color.accent.opacity(0.5) : Tokens.V1.Color.rule))
          .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .accessibilityLabel("豆包" + choice.label)
        .accessibilityAddTraits(active ? .isSelected : [])
        .runtimeAccessibilityIdentifier("speech.import.method.\(choice.rawValue)")
      }
    }
    .accessibilityElement(children: .contain).accessibilityLabel("识别方式")
  }
}
