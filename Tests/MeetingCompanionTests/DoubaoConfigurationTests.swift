import AVFAudio
import Foundation
import Synchronization
import Testing
@testable import FishMeetingCore
@testable import FishMeetingUI

@Test func voicePreferencesAreIndependentAndKeepPreviousDefaults() throws {
  let suite = "test-doubao-" + UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: suite))
  defer { defaults.removePersistentDomain(forName: suite) }
  var live = DoubaoLiveOptions.load(from: defaults)
  #expect(live.delay == .high && live.rate == .hz16000)
  #expect(live.silenceMS == 800)
  #expect(live.request.count == 5 && live.request.values.allSatisfy { $0 })
  live.delay = .medium
  live.silenceMS = 1200
  live.text.removeFillers = false
  defaults.set(try JSONEncoder().encode(live), forKey: DoubaoLiveOptions.preferenceKey)
  #expect(DoubaoLiveOptions.load(from: defaults) == live)
  #expect(DoubaoFileOptions.load(from: defaults).text.removeFillers)
  #expect(DoubaoVoiceOptions.load(from: defaults).sampleRate == .hz24000)
  defaults.set(Data([0xFF]), forKey: DoubaoLiveOptions.preferenceKey)
  #expect(DoubaoLiveOptions.load(from: defaults) == DoubaoLiveOptions())
}

@Test func realtimeHonorsSelectionAndRestoresSpeakerPreferenceAfterLowDelay() throws {
  var options = DoubaoLiveOptions()
  options.delay = .low
  options.silenceMS = 1200
  options.rate = .hz48000
  options.text.normalizeNumbers = false
  options.text.punctuation = false
  options.wordTimestamps = false
  let command = try DoubaoRealtimeProtocol.command("session.create", options: options)
  let body = try #require(try JSONSerialization.jsonObject(with: Data(command.utf8)) as? [String: Any])
  let session = try #require(body["session"] as? [String: Any])
  let audio = try #require(session["audio"] as? [String: Any])
  let input = try #require(audio["input"] as? [String: [String: Any]])
  #expect(input["format"]?["rate"] as? Int == 48000)
  #expect(input["transcription"]?["delay"] as? String == "low")
  #expect(input["turn_detection"]?["silence_duration_ms"] as? Int == 1200)
  let ext = try #require(body["extension"] as? [String: [String: Bool]])
  #expect(ext["request"] == ["enable_itn": false, "enable_punc": false, "enable_ddc": true,
                             "enable_speaker_info": false, "show_words_timestamps": false])
  #expect(options.text.speakers)
  options.delay = .medium
  #expect(options.request["enable_speaker_info"] == true)
  options.text.speakers = false
  #expect(options.request["enable_speaker_info"] == false)
}

private final class RateSocket: DoubaoSocket {
  let packets = Mutex<[Int]>([])
  let rate = Mutex<Int>(0)
  private let events = AsyncStream.makeStream(of: String.self)
  func send(_ text: String) async throws {
    let json = try #require(try JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any])
    switch json["type"] as? String {
    case "session.create":
      let session = try #require(json["session"] as? [String: Any])
      let audio = try #require(session["audio"] as? [String: Any])
      let input = try #require(audio["input"] as? [String: [String: Any]])
      let hz = try #require(input["format"]?["rate"] as? Int)
      rate.withLock { $0 = hz }
      events.continuation.yield(#"{"type":"session.created"}"#)
    case "input_audio_buffer.append":
      let packet = try #require(Data(base64Encoded: json["audio"] as? String ?? ""))
      packets.withLock { $0.append(packet.count) }
    case "session.close":
      events.continuation.yield(#"{"type":"session.closed"}"#)
    default: Issue.record("Unexpected message type")
    }
  }
  func receive() async throws -> URLSessionWebSocketTask.Message {
    for await event in events.stream { return .string(event) }
    throw CancellationError()
  }
  func cancel() { events.continuation.finish() }
}

@Test(arguments: DoubaoLiveOptions.Rate.allCases)
func configuredAudioRateMatchesPacketsAndReplay(rate: DoubaoLiveOptions.Rate) async throws {
  let socket = RateSocket()
  var options = DoubaoLiveOptions()
  options.rate = rate
  let archive = LiveReplayArchive(rate: rate)
  let engine = try DoubaoRealtimeEngine(apiKey: "test", archive: archive, options: options) { _ in socket }
  try await engine.start(language: .auto)
  let format = try #require(AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: Double(rate.rawValue),
                                         channels: 1, interleaved: false))
  let frames = AVAudioFrameCount(rate.rawValue / 5)
  let buffer = try #require(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: frames))
  buffer.frameLength = frames
  buffer.int16ChannelData![0].update(repeating: 450, count: Int(frames))
  try engine.feed(buffer, source: .others, at: 0)
  await engine.stop()
  #expect(socket.rate.withLock { $0 } == rate.rawValue)
  let packet = rate.rawValue * 80 / 1000 * 2
  #expect(socket.packets.withLock { $0 } == [packet, packet, packet / 2])
  let row = TranscriptSegment(t0: 0, t1: 0.2, text: "测试", isFinal: true, source: .others)
  let player = try AVAudioPlayer(data: archive.wave(for: row))
  #expect(player.format.sampleRate == Double(rate.rawValue))
  #expect(abs(player.duration - 0.2) < 0.001)
}

@Test func fileRecognitionSerializesOnlyActiveOptions() throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
  defer { try? FileManager.default.removeItem(at: root) }
  let source = root.appendingPathComponent("sample")
  let output = root.appendingPathComponent("request.json")
  try Data([1, 2, 3, 4]).write(to: source)
  var file = DoubaoFileOptions()
  file.speakerMode = .meeting
  file.detectLanguage = true
  file.splitOnSilence = true
  file.silenceMS = 1300
  file.text.removeFillers = false
  file.text.normalizeNumbers = false
  try DoubaoFileRecognition.encodeBody(source, to: output, options: file)
  let json = try #require(try JSONSerialization.jsonObject(with: Data(contentsOf: output)) as? [String: Any])
  let request = try #require(json["request"] as? [String: Any])
  #expect(request["ssd_version"] as? String == "300")
  #expect(request["enable_ddc"] as? Bool == false)
  #expect(request["enable_itn"] as? Bool == false)
  #expect(request["enable_auto_lang"] as? Bool == true)
  #expect(request["end_window_size"] as? Int == 1300)
  file.text.speakers = false
  file.splitOnSilence = false
  #expect(file.request["enable_speaker_info"] as? Bool == false)
  #expect(file.request["show_utterances"] as? Bool == true)
  #expect(file.request["end_window_size"] == nil && file.request["ssd_version"] == nil)
}

@Test func synthesisKeepsTheSelectedVoiceAndUsesVoiceSettings() throws {
  var options = DoubaoVoiceOptions()
  options.volume = 1.3
  options.pitch = -3
  options.qualityFirst = false
  options.language = .zh
  options.sampleRate = .hz44100
  let req = try DoubaoSpeechSynthesis.request(text: "示例", voice: "custom-id", speed: 1.2,
                                             key: "fake", options: options)
  let body = try #require(req.httpBody)
  let json = try #require(try JSONSerialization.jsonObject(with: body) as? [String: Any])
  let voice = try #require(json["voice_settings"] as? [String: Any])
  let format = try #require(json["output_format"] as? [String: Any])
  #expect(req.url?.path.hasSuffix("/custom-id/streaming") == true)
  #expect(json["language_code"] as? String == "zh")
  #expect(voice["volume"] as? Double == 1.3)
  #expect(voice["speed"] as? Double == 1.2)
  #expect(voice["pitch"] as? Int == -3)
  #expect(voice["fidelity_boost"] as? Bool == false)
  #expect(format["sample_rate"] as? Int == 44100)
}

@Test func speechLinksGoToProjectControlsAndSeparateOfficialDocuments() {
  #expect(DoubaoService.activationURL.path == "/speech/new/setting/activate")
  #expect(DoubaoService.keysURL.path == "/speech/new/setting/apikeys")
  for url in [DoubaoService.activationURL, DoubaoService.keysURL] {
    #expect(url.scheme == "https" && url.host == "console.volcengine.com")
    #expect(url.query == "projectName=default")
  }
  let docs = DoubaoService.allCases.map(\.documentation)
  #expect(Set(docs).count == 3)
  #expect(docs.allSatisfy { $0.host == "docs.volcengine.com" })
}
