import AVFAudio
import FishMeetingCore
import SwiftUI

private typealias TTS = DoubaoSpeechSynthesis

struct DoubaoReadAloudSettings: View {
  @AppStorage(TTS.voicePreference) private var voice = TTS.defaultVoice
  @AppStorage(TTS.speedPreference) private var speed = 1.0
  @SpeechPreferences private var options: DoubaoVoiceOptions
  @State private var key = ""
  @State private var sample = "欢迎使用 FishMeeting。今天的会议已结束，以下是讨论要点和下一步安排。"
  let isAccessible: Bool
  let suffix: String?
  let onSave: () -> Void

  private static let voices = [
    ("团子", TTS.defaultVoice),
    ("悠悠君子", "multi_male_youyoujunzi_v3_uranus_bigtts"),
    ("知性女声", "multi_female_zhixingnv_v3_uranus_bigtts"),
    ("云舟", "multi_male_m191_v3_uranus_bigtts"),
    ("温柔小雅", "multi_female_wenrouxiaoya_v3_uranus_bigtts"),
    ("小天", "multi_male_taocheng_v3_uranus_bigtts"),
    ("阳光青年", "multi_male_yangguangqingnian_v3_uranus_bigtts"),
    ("Jamie", "multi_male_jamie_v3_uranus_bigtts")
  ]

  var body: some View {
    SettingsFormGroup("纪要朗读", hint: "使用独立保存的语音密钥。仅在试听或朗读时发送文字，按用量计费。") {
      if isAccessible {
        SecretRow(
          label: "豆包语音 API Key", isSaved: suffix != nil, suffix: suffix, draft: $key,
          onSave: {
            let value = key.trimmingCharacters(in: .whitespacesAndNewlines)
            try ProviderCredentials.shared.save(value, account: TTS.account)
            onSave()
          })
          .frame(maxWidth: .infinity, alignment: .leading)
          .padding(Tokens.V1.Space.md)
      }
      SettingsFormRow("朗读音色", isFirst: !isAccessible) {
        VStack(alignment: .trailing, spacing: 8) {
          ChoiceGrid(label: "朗读音色", selection: $voice,
            options: Self.voices.map { ($0.1, $0.0) }).frame(width: 336)
          HStack {
            if !Self.voices.contains(where: { $0.1 == voice }) {
              Text("自定义音色").font(.caption).foregroundStyle(Tokens.V1.Color.ink3)
            }
            Link("查看音色库 ↗", destination: DoubaoService.voicesURL).font(.callout)
          }
        }
      }
      SettingsFormRow("音色 ID", labelDetail: "可粘贴其他 3.0 音色 ID") {
        TextField("输入 3.0 音色 ID", text: $voice)
          .textFieldStyle(.roundedBorder).frame(width: 262).help(voice)
      }
      SettingsFormRow("朗读语言") {
        ChoiceGrid(label: "朗读语言", selection: $options.language,
          options: DoubaoVoiceOptions.Language.allCases.map { ($0, $0.name) }).frame(width: 336)
      }
    }

    SettingsFormGroup("声音调节", hint: "调整后自动保存，试听和朗读使用相同参数。") {
      adjustment("语速", value: $speed, range: 0.5...2, step: 0.1, first: true)
      adjustment("音量", value: $options.volume, range: 0.5...2, step: 0.1)
      adjustment("音高", value: Binding(get: { Double(options.pitch) },
                                     set: { options.pitch = Int($0.rounded()) }),
                 range: -12...12, step: 1, pitch: true)
      SettingsFormRow("输出采样率", labelDetail: "MP3 音频，默认 24 kHz") {
        V1SegmentedPicker("输出采样率", selection: $options.sampleRate,
          options: DoubaoVoiceOptions.Rate.allCases.map {
            .init($0, $0 == .hz44100 ? "44.1 kHz" : "\($0.rawValue / 1000) kHz")
          })
      }
      SpeechToggle(title: "音质优先", detail: "关闭后优先缩短合成等待时间", parameter: "fidelity_boost",
                   value: $options.qualityFirst)
    } accessory: {
      Button("恢复默认") {
        options = .init()
        voice = TTS.defaultVoice
        speed = 1
      }.buttonStyle(.v1Quiet)
        .disabled(options == .init() && speed == 1 && voice == TTS.defaultVoice)
        .help("恢复默认音色、语言和声音参数，保留密钥")
    }

    SettingsFormGroup("试听", hint: "可编辑试听文本，最多 120 字。") {
      VStack(alignment: .leading, spacing: 12) {
        TextField("输入一段话试听", text: $sample, axis: .vertical)
          .lineLimit(2...4).textFieldStyle(.plain)
          .onChange(of: sample) { _, value in
            if value.count > 120 { sample = String(value.prefix(120)) }
          }
        HStack {
          Text("\(sample.count) / 120").font(.caption).monospacedDigit().foregroundStyle(.secondary)
          Spacer()
          DoubaoReadAloudButton(text: sample, preview: true)
            .disabled(!isAccessible || suffix == nil || !key.isEmpty ||
                      sample.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ||
                      voice.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
      }
      .padding(16)
    }
  }

  private func adjustment(_ title: String, value: Binding<Double>, range: ClosedRange<Double>,
                          step: Double, first: Bool = false, pitch: Bool = false) -> some View {
    SettingsFormRow(title, isFirst: first) {
      Slider(value: value, in: range, step: step).frame(width: 174).accessibilityLabel(title)
      Text(pitch ? String(format: "%+.0f", value.wrappedValue) : String(format: "%.1f×", value.wrappedValue))
        .monospacedDigit().frame(width: 48, alignment: .trailing)
      Stepper(title, value: value, in: range, step: step).labelsHidden()
    }
  }
}

private extension DoubaoVoiceOptions.Language {
  var name: String {
    switch self {
    case .auto: "自动"
    case .zh: "中文"
    case .en: "英语"
    case .ja: "日语"
    case .ko: "韩语"
    case .fr: "法语"
    case .de: "德语"
    case .es: "西班牙语"
    }
  }
}

struct DoubaoReadAloudButton: View {
  let text: String
  var preview = false
  @AppStorage(TTS.voicePreference) private var voice = TTS.defaultVoice
  @AppStorage(TTS.speedPreference) private var speed = 1.0
  @State private var requestID: UUID?
  @State private var loading = false
  @State private var problem: String?

  var body: some View {
    Button {
      if requestID == nil {
        loading = true
        requestID = UUID()
      } else {
        requestID = nil
      }
    } label: {
      Label(
        requestID == nil ? (preview ? "试听" : "朗读纪要") : (loading ? "取消合成" : "停止朗读"),
        systemImage: requestID == nil ? "speaker.wave.2" : "stop.fill")
    }
    .buttonStyle(.v1Outline)
    .help("将当前文字分段发送给豆包 TTS 3.0 合成语音")
    .runtimeAccessibilityIdentifier(preview ? "settings.doubao.preview" : "library.minutes.read-aloud")
    .task(id: requestID) {
      guard let id = requestID else { return }
      defer { if requestID == id { requestID = nil } }
      do {
        let voiceID = voice
        let rate = speed
        let options = DoubaoVoiceOptions.load()
        let saved = try await Task.detached { try ProviderCredentials.shared.load(account: TTS.account) }.value
        try Task.checkCancellation()
        guard let key = saved, !key.isEmpty
        else { throw TTS.Failure.missingKey }
        let chunks = TTS.paragraphs(text)
        guard !chunks.isEmpty else { throw TTS.Failure.malformed }
        for chunk in chunks {
          try Task.checkCancellation()
          loading = true
          let data = try await TTS.synthesize(chunk, voice: voiceID, speed: rate, key: key, options: options)
          try Task.checkCancellation()
          let player = try AVAudioPlayer(data: data)
          guard player.play() else { throw TTS.Failure.malformed }
          loading = false
          defer { player.stop() }
          while player.isPlaying { try await Task.sleep(for: .milliseconds(80)) }
        }
      } catch {
        guard !Task.isCancelled, requestID == id else { return }
        problem = (error as? TTS.Failure)?.errorDescription ?? "请检查网络、语音密钥和音频输出设备。"
      }
    }
    .onDisappear { requestID = nil }
    .onChange(of: text) { _, _ in requestID = nil }
    .alert("无法朗读", isPresented: Binding(
      get: { problem != nil }, set: { if !$0 { problem = nil } }
    )) {
      Button("知道了") { problem = nil }
    } message: {
      Text(problem ?? "")
    }
  }
}
