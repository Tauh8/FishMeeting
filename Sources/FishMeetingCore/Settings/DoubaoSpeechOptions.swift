import Foundation

/// Non-secret options only. Each task takes one immutable snapshot when it begins.
public protocol DoubaoSpeechOptions: Codable, Equatable, Sendable {
  static var preferenceKey: String { get }
  init()
}

extension DoubaoSpeechOptions {
  public static func decode(_ data: Data?) -> Self {
    guard let data, let value = try? JSONDecoder().decode(Self.self, from: data) else { return Self() }
    return value
  }

  public static func load(from defaults: UserDefaults = .standard) -> Self {
    decode(defaults.data(forKey: preferenceKey))
  }
}

public struct DoubaoTextOptions: Codable, Equatable, Sendable {
  public var speakers = true
  public var punctuation = true
  public var normalizeNumbers = true
  public var removeFillers = true
  public init() {}

  var request: [String: Bool] {
    ["enable_speaker_info": speakers, "enable_punc": punctuation,
     "enable_itn": normalizeNumbers, "enable_ddc": removeFillers]
  }
}

public struct DoubaoLiveOptions: DoubaoSpeechOptions {
  public static let preferenceKey = "fishmeeting.doubao.live.v1"
  public enum Delay: String, Codable, Sendable, CaseIterable { case low, medium, high }
  public enum Rate: Int, Codable, Sendable, CaseIterable {
    case hz8000 = 8000, hz16000 = 16000, hz24000 = 24000, hz48000 = 48000
  }
  public var delay: Delay = .high
  public var rate: Rate = .hz16000
  public var silenceMS = 800
  public var wordTimestamps = true
  public var text = DoubaoTextOptions()
  public init() {}

  public var supportsSpeakers: Bool { delay != .low }
  var request: [String: Bool] {
    var options = text.request
    options["enable_speaker_info"] = supportsSpeakers && text.speakers
    options["show_words_timestamps"] = wordTimestamps
    return options
  }
}

public struct DoubaoFileOptions: DoubaoSpeechOptions {
  public static let preferenceKey = "fishmeeting.doubao.file.v1"
  public enum SpeakerMode: String, Codable, Sendable, CaseIterable {
    case automatic, conversation = "200", meeting = "300"
  }
  public var speakerMode: SpeakerMode = .automatic
  public var text = DoubaoTextOptions()
  public var detectLanguage = false
  public var splitOnSilence = false
  public var silenceMS = 800
  public init() {}

  var request: [String: Any] {
    var options: [String: Any] = text.request
    options["model_name"] = "bigmodel"
    // Sentence timestamps are required to publish and replay the imported recording.
    options["show_utterances"] = true
    if text.speakers && speakerMode != .automatic { options["ssd_version"] = speakerMode.rawValue }
    if detectLanguage { options["enable_auto_lang"] = true }
    if splitOnSilence { options["end_window_size"] = min(5000, max(300, silenceMS)) }
    return options
  }
}

public struct DoubaoVoiceOptions: DoubaoSpeechOptions {
  public static let preferenceKey = "fishmeeting.doubao.voice.v1"
  public enum Language: String, Codable, Sendable, CaseIterable {
    case auto, zh, en, ja, ko, fr, de, es
  }
  public enum Rate: Int, Codable, Sendable, CaseIterable {
    case hz16000 = 16000, hz24000 = 24000, hz44100 = 44100, hz48000 = 48000
  }
  public var language: Language = .auto
  public var sampleRate: Rate = .hz24000
  public var volume = 1.0
  public var pitch = 0
  public var qualityFirst = true
  public init() {}
}
