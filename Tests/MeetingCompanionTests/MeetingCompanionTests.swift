import AVFAudio
import Foundation
import Synchronization
import Testing
import Security
@_spi(KeychainVerification) @testable import FishMeetingCore

final class MemorySecrets: ProviderSecretStore {
  let secrets = Mutex<[String: String]>([:])
  func save(_ secret: String, account: String) { secrets.withLock { $0[account] = secret } }
  func load(account: String) -> String? { secrets.withLock { $0[account] } }
  func contains(account: String) -> Bool { load(account: account) != nil }
}

@Test @MainActor func cloudOptInPersistsWithoutSerializingKeys() throws {
  let name = "test-fishmeeting-" + UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: name))
  defer { defaults.removePersistentDomain(forName: name) }
  let secrets = MemorySecrets()
  let settings = ProviderSettingsStore(defaults: defaults, secretStore: secrets)
  #expect(settings.binding(for: .liveTranscriber).providerID == LocalModelKnownIDs.qwenProvider)
  settings.selectProvider(id: DoubaoRealtimeEngine.providerID, for: .liveTranscriber)
  let id = try #require(settings.selection(for: .liveTranscriber)?.channelID)
  let channel = try #require(settings.configuration.channel(id: id))
  try settings.saveSecret("fake-asr-secret", slot: .apiKey, forChannel: channel)
  let restored = ProviderSettingsStore(defaults: defaults, secretStore: secrets)
  let binding = try #require(restored.bindings(for: .auto).first { $0.role == .liveTranscriber })
  #expect(binding.providerID == DoubaoRealtimeEngine.providerID)
  #expect(!binding.usesAutomaticLanguageRouting)
  #expect(try restored.loadSecret(slot: .apiKey, for: binding) == "fake-asr-secret")
  #expect(restored.postMeetingTranscriptionMode == .liveTranscript)
  let data = try #require(defaults.data(forKey: "provider-configuration"))
  #expect(data.range(of: Data("fake-asr-secret".utf8)) == nil)
  let gate = LocalModelAssetManager.makePreviewReady().startGate(forProviderID: binding.providerID)
  guard case .systemManaged = gate else { Issue.record("Unexpected local model requirement"); return }
  restored.selectAutomaticLiveTranscriberRouting()
  #expect(restored.binding(for: .liveTranscriber).providerID == "qwen3-asr-0.6b")
}

@Test func speechSynthesisRequestAndChunks() throws {
  typealias TTS = DoubaoSpeechSynthesis
  let request = try TTS.request(text: "会议决定", voice: TTS.defaultVoice, speed: 1.2, key: "fake")
  #expect(request.url?.absoluteString == "https://voice.cn-beijing.volces.com/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming")
  #expect(request.value(forHTTPHeaderField: "X-Api-Key") == "fake")
  let payload = try #require(request.httpBody)
  let body = try #require(try JSONSerialization.jsonObject(with: payload) as? [String: Any])
  #expect(body["model_id"] as? String == "doubao-seed-tts-3.0")
  #expect(body["text"] as? String == "会议决定")
  #expect(throws: TTS.Failure.self) { try TTS.request(text: "test", voice: "../", speed: 1, key: "fake") }
  var result = TTS.AudioResponse()
  #expect(try !result.append(#"{"event":"ready"}"#))
  #expect(try !result.append(#"{"event":"audio","audio":"AQI="}"#))
  #expect(try !result.append(#"{"event":"audio","audio":"Aw=="}"#))
  #expect(try result.append(#"{"event":"final","reason":"TTS_STREAM_FINAL_REASON_CLOSED"}"#))
  #expect(result.audio == Data([1,2,3]))
  #expect(throws: TTS.Failure.self) { try result.append(#"{"event":"error"}"#) }
  let text = String(repeating: "甲方确认方案。", count: 1600)
  let pieces = TTS.paragraphs("# **纪要**\n" + text)
  #expect(pieces.allSatisfy { $0.count <= 320 })
  #expect(pieces.joined().replacingOccurrences(of: "\n", with: "") == "纪要" + text)
}

@Test func realtimeMessages() throws {
  typealias Wire = DoubaoRealtimeProtocol
  #expect(throws: Wire.Failure.self) { try Wire.request(key: " ") }
  let request = try Wire.request(key: "fake")
  #expect(request.url?.absoluteString == "wss://openspeech.bytedance.com/api/v3/speech-to-text/realtime")
  #expect(request.value(forHTTPHeaderField: "X-Api-Key") == "fake")
  let command = try Wire.command("session.create")
  #expect(command.contains("seed-asr-realtime-2.0"))
  #expect(command.contains("server_vad"))
  let body = try #require(try JSONSerialization.jsonObject(with: Data(command.utf8)) as? [String: Any])
  let options = try #require(body["extension"] as? [String: [String: Bool]])
  #expect(options["request"] == ["enable_speaker_info": true, "enable_punc": true, "enable_itn": true,
                                  "enable_ddc": true, "show_words_timestamps": true])
  #expect(command.contains(#""delay":"high""#))
  #expect(command.contains(#""rate":16000"#))
  #expect(command.contains(#""silence_duration_ms":800"#))
  var timeline = Wire.Timeline(source: .me, origin: 37)
  let start = try Wire.Event.decode(.string(#"{"type":"input_audio_buffer.speech_started","item_id":"a","audio_start_ms":200}"#))
  #expect(timeline.accept(start, sentSeconds: 1) == nil)
  let partial = try Wire.Event.decode(.string(#"{"type":"conversation.item.input_audio_transcription.partial","item_id":"a","partial_transcript":"正在"}"#))
  #expect(timeline.accept(partial, sentSeconds: 1)?.isFinal == false)
  let stop = try Wire.Event.decode(.string(#"{"type":"input_audio_buffer.speech_stopped","item_id":"a","audio_end_ms":1500}"#))
  _ = timeline.accept(stop, sentSeconds: 2)
  let final = try Wire.Event.decode(.string(#"{"type":"conversation.item.input_audio_transcription.completed","item_id":"a","transcript":"正在开会"}"#))
  #expect(timeline.accept(final, sentSeconds: 2) == TranscriptSegment(t0: 37.2, t1: 38.5, text: "正在开会", isFinal: true, source: .me))
  #expect(timeline.accept(final, sentSeconds: 2) == nil)
  #expect(throws: Wire.Failure.self) { try Wire.Event.decode(.string(#"{"type":"session.failed"}"#)) }
}

private final class SimulatedSocket: DoubaoSocket {
  private let stream = AsyncStream.makeStream(of: String.self)
  private let input = Mutex<Data>(Data())
  private let ready = Mutex<Bool>(false)
  func send(_ text: String) async throws {
    let body = try JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any]
    switch body?["type"] as? String {
    case "session.create":
      stream.continuation.yield(#"{"type":"session.created"}"#)
    case "input_audio_buffer.append":
      #expect(ready.withLock { $0 })
      let payload = try #require(body?["audio"] as? String)
      let bytes = try #require(Data(base64Encoded: payload))
      input.withLock { $0.append(bytes) }
    case "session.close":
      let received = input.withLock { $0 }
      #expect(received.count == 3200)
      let transcript = received[1] < 128 ? "正向" : "负向"
      stream.continuation.yield(#"{"type":"input_audio_buffer.speech_started","item_id":"1","audio_start_ms":0}"#)
      stream.continuation.yield(#"{"type":"conversation.item.input_audio_transcription.completed","item_id":"1","transcript":"\#(transcript)"}"#)
      stream.continuation.yield(#"{"type":"session.closed"}"#)
    default: Issue.record("Unexpected ASR command")
    }
  }
  func receive() async throws -> URLSessionWebSocketTask.Message {
    for await value in stream.stream {
      if value.contains("session.created") { ready.withLock { $0 = true } }
      return .string(value)
    }
    throw CancellationError()
  }
  func cancel() { stream.continuation.finish() }
}

@Test func captureBothSourcesAndDrainLastWords() async throws {
  let engine = try DoubaoRealtimeEngine(apiKey: "fake", connect: { _ in SimulatedSocket() })
  try await engine.start(language: .auto)
  let format = try #require(AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16000, channels: 1, interleaved: false))
  let audio = try #require(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 1600))
  audio.frameLength = 1600
  for source in AudioSource.allCases {
    audio.int16ChannelData![0].update(repeating: source == .me ? 500 : -500, count: 1600)
    try engine.feed(audio, source: source, at: source == .me ? 15 : 42)
  }
  await engine.stop()
  var final: [TranscriptSegment] = []
  for await segment in engine.results { final.append(segment) }
  #expect(final.count == 2)
  #expect(final.contains(TranscriptSegment(t0: 15, t1: 15.1, text: "正向", isFinal: true, source: .me)))
  #expect(final.contains(TranscriptSegment(t0: 42, t1: 42.1, text: "负向", isFinal: true, source: .others)))
}

private struct MockLLM: HTTPTransport {
  let standard: Bool
  var minutes = false
  var textOnly = false
  func data(for request: URLRequest) async throws -> (Data, HTTPURLResponse) { throw CancellationError() }
  func upload(for request: URLRequest, fromFile: URL) async throws -> (Data, HTTPURLResponse) { throw CancellationError() }
  func lines(for request: URLRequest) async throws -> (AsyncThrowingStream<String, Error>, HTTPURLResponse) {
    let url = try #require(request.url)
    #expect(url.path.hasSuffix("/chat/completions"))
    #expect(!url.path.contains("chat/completions/chat"))
    #expect(request.value(forHTTPHeaderField: "Authorization") == "Bearer fake")
    let payload = try #require(request.httpBody)
    let body = try #require(try JSONSerialization.jsonObject(with: payload) as? [String: Any])
    #expect(body["model"] as? String == "fixture-model")
    if standard {
      #expect(body["enable_thinking"] == nil)
      #expect(body["reasoning_effort"] == nil)
    }
    let http = try #require(HTTPURLResponse(url: url, statusCode: 200, httpVersion: nil, headerFields: ["Content-Type": "text/event-stream"]))
    let content: String
    if minutes {
      let messages = try #require(body["messages"] as? [[String: Any]])
      #expect(!String(decoding: payload, as: UTF8.self).contains("例会截图文字"))
      if textOnly {
        let prompt = try #require(messages.last?["content"] as? String)
        #expect(prompt.contains("周明：我来订会议室"))
        #expect(!prompt.contains("各画面的会议时间"))
      } else {
        let parts = try #require(messages.last?["content"] as? [[String: Any]])
        #expect(parts.compactMap { $0["type"] as? String } == ["text", "image_url"])
        let prompt = try #require(parts.first?["text"] as? String)
        #expect(prompt.contains("周明：我来订会议室"))
        #expect(prompt.contains("00:00:01"))
        let image = try #require(parts.last?["image_url"] as? [String: String])
        #expect(image["url"]?.hasPrefix("data:image/jpeg;base64,/9j/") == true)
      }
      content = """
        {"coreConclusions":[{"kind":"decision","text":"明天开会，预订会议室。"}],
         "keyDiscussions":[],"decisions":[],"actionItems":[],"openQuestions":[]}
        """
    } else {
      content = "会议摘要"
    }
    let event = try JSONSerialization.data(withJSONObject: [
      "choices": [["delta": ["content": content], "index": 0, "finish_reason": "stop"] as [String: Any]]
    ])
    return (AsyncThrowingStream { continuation in
      continuation.yield("data: " + String(decoding: event, as: UTF8.self))
      continuation.yield("")
      continuation.yield("data: [DONE]")
      continuation.yield("")
      continuation.finish()
    }, http)
  }
}

@Test func chatPresetsAndCustomEndpoints() async throws {
  var endpoints = ProviderRegistry.chatPresets.map { ($0.id, $0.defaultBaseURL) }
  endpoints.append(("custom-openai-compatible", "http://127.0.0.1:8080/v1/chat/completions"))
  for (id, address) in endpoints {
    let base = try #require(URL(string: address))
    let client = OpenAICompatibleLLMClient(
      configuration: .init(providerID: id, baseURL: base, apiKey: "fake", model: "fixture-model"),
      transport: MockLLM(standard: id != "custom-openai-compatible"),
      diagnosticsLedger: .init(disabled: true))
    let response = try await client.complete(LLMRequest(systemPrompt: "总结", userPrompt: "会议记录"))
    #expect(response.text == "会议摘要")
  }
}

@Test func doubaoLiveTranscriptCanBecomeMinutes() async throws {
  let metadata = MeetingMetadata(
    title: "计划会", language: .auto, status: .completed, providers: [],
    liveTranscriber: LiveTranscriberRecord(providerID: DoubaoRealtimeEngine.providerID, report: nil))
  let snapshot = MeetingTranscriptSnapshot(metadata: metadata, transcript: nil, transcriptFingerprint: nil)
  #expect(LiveTranscriptRoute.rejection(in: snapshot) == nil)
  #expect(LiveTranscriptRoute.metadataAvailability(metadata) == nil)
  var timeline = DoubaoRealtimeProtocol.Timeline(source: .others, origin: 0)
  let utterance = try DoubaoRealtimeProtocol.Event.decode(
    .string(#"{"type":"conversation.item.input_audio_transcription.completed","item_id":"1","transcript":"明天开会。\n地点待定。"}"#))
  let candidate = timeline.accept(utterance, sentSeconds: 2)
  let segment = try #require(candidate)
  let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: url) }
  let writer = try LiveTranscriptWriter(fileURL: url)
  try await writer.append(segment)
  try await writer.finish()
  let prepared = try LiveTranscriptRoute.prepare(Data(contentsOf: url))
  #expect(prepared.publication.segments.first?.text == "明天开会。 地点待定。")
}

@Test @MainActor func customChannelSettingsAreUsedForBothSummaries() throws {
  let name = "test-fishmeeting-" + UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: name))
  defer { defaults.removePersistentDomain(forName: name) }
  let secrets = MemorySecrets()
  let settings = ProviderSettingsStore(defaults: defaults, secretStore: secrets)
  let roles: Set<ProviderRole> = [.liveSummaryLLM, .minutesLLM]
  let channel = try settings.createChannel(
    name: "测试渠道", providerID: "custom-openai-compatible",
    baseURL: "https://provider.example.com/v1", supportedRoles: roles, availableModels: ["fixture-model"])
  try settings.saveSecret("fake", slot: .apiKey, forChannel: channel)
  for role in roles { try settings.selectChannel(channelID: channel.id, for: role) }
  let restored = ProviderSettingsStore(defaults: defaults, secretStore: secrets)
  for role in roles {
    let client = try #require(try restored.makeLLMClient(for: role) as? OpenAICompatibleLLMClient)
    #expect(client.configuration.baseURL.absoluteString == channel.baseURL)
    #expect(client.configuration.apiKey == "fake")
    #expect(client.configuration.model == "fixture-model")
  }
}

@Test func convertSystemAudioForRealtimeTranscription() async throws {
  let engine = try DoubaoRealtimeEngine(apiKey: "fake", connect: { _ in SimulatedSocket() })
  try await engine.start(language: .auto)
  let format = try #require(AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 2))
  let audio = try #require(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 480))
  audio.frameLength = 480
  for index in 0..<2 {
    audio.floatChannelData![index].update(repeating: 0.25, count: 480)
  }
  for i in 0..<10 {
    try engine.feed(audio, source: .others, at: Double(i) * 0.01)
  }
  await engine.stop()
  var segments: [TranscriptSegment] = []
  for await segment in engine.results { segments.append(segment) }
  #expect(segments.count == 1)
  #expect(segments.first?.source == .others)
  #expect(segments.first?.t1 == 0.1)
}

@Test func publishMeetingWithNoBatchServiceAndReadBackMinutes() async throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let store = MeetingStore(rootDirectory: root)
  let record = try store.createMeeting(title: "项目复盘", language: .auto, providers: [])
  let writer = try LiveTranscriptWriter(fileURL: record.paths.liveTranscript)
  try await writer.append(.init(t0: 0, t1: 2, text: "我们明天开会。", isFinal: true, source: .me))
  try await writer.append(.init(t0: 3, t1: 4, text: "我来订会议室。", isFinal: true, source: .others, speaker: "说话人 1"))
  try JSONEncoder().encode(["说话人 1": "周明"]).write(to: LiveSpeakerNames.url(in: record.paths.directory))
  let slides = MeetingSlides.directory(record.paths.directory)
  try FileManager.default.createDirectory(at: slides, withIntermediateDirectories: true)
  try MeetingSlides.save(slideFixture(1), at: 1, in: record.paths.directory)
  try "例会截图文字".write(to: slides.appendingPathComponent("000001000.txt"), atomically: true, encoding: .utf8)
  try await writer.finish()
  let ended = try store.updateStatus(
    .completed, endedAt: Date(),
    liveTranscriber: LiveTranscriberRecord(providerID: DoubaoRealtimeEngine.providerID, report: nil),
    for: record)
  let client = OpenAICompatibleLLMClient(
    configuration: .init(baseURL: URL(string: "https://provider.example.com/v1")!,
                         apiKey: "fake", model: "fixture-model"),
    transport: MockLLM(standard: false, minutes: true), diagnosticsLedger: .init(disabled: true))
  let pipeline = PostMeetingPipeline(
    minutesClient: client, meetingStore: store,
    dictionaryStore: DictionaryStore(fileURL: root.appendingPathComponent("dictionary.json")))
  let result = try await pipeline.runLiveTranscript(
    at: record.paths, input: nil, expecting: PostMeetingRecoveryRun(ended.metadata),
    beforeDecode: nil, diagnosticLedger: .init(disabled: true))
  #expect(result.transcriptSegmentCount == 2)
  let published = try store.readTranscriptSnapshot(at: record.paths)
  #expect(published.verifiedSource == .liveTranscript)
  #expect(published.metadata.transcriptSource?.provider == DoubaoRealtimeEngine.providerID)
  #expect(published.transcript?.contains("我来订会议室") == true)
  let minutes = try await pipeline.regenerateMinutes(at: record.paths, languages: [.chinese])
  #expect(minutes.wroteMinutesFull)
  let text = try String(contentsOf: record.paths.minutes, encoding: .utf8)
  #expect(DoubaoSpeechSynthesis.paragraphs(text).joined().contains("明天开会，预订会议室"))
  let textClient = OpenAICompatibleLLMClient(
    configuration: client.configuration,
    transport: MockLLM(standard: false, minutes: true, textOnly: true), diagnosticsLedger: .init(disabled: true))
  let textPipeline = PostMeetingPipeline(
    minutesClient: textClient, meetingStore: store,
    dictionaryStore: DictionaryStore(fileURL: root.appendingPathComponent("dictionary.json")))
  let plain = try await textPipeline.regenerateMinutes(
    at: record.paths, languages: [.chinese], includeSlides: false)
  #expect(plain.wroteMinutesFull)
}

@Test func diarizedTurnsPersistAndReplay() async throws {
  typealias Wire = DoubaoRealtimeProtocol
  let archive = LiveReplayArchive()
  var timeline = Wire.Timeline(source: .others, origin: 42, archive: archive)
  let event = try Wire.Event.decode(.string(#"""
  {"type":"conversation.item.input_audio_transcription.completed","item_id":"one",
  "words":[{"text":"甲","start_ms":40,"end_ms":100},{"text":"乙","start_ms":540,"end_ms":700}],
  "extension":{"segments":[{"speaker":"6","start_ms":0,"end_ms":450,"text":"甲"},
  {"speaker":3,"start_ms":500,"end_ms":800,"text":"乙"},
  {"speaker":"6","start_ms":900,"end_ms":1500,"text":"好"}]}}
  """#))
  let turns = timeline.acceptAll(event, sentSeconds: 2)
  #expect(turns.map(\.speakerLabel) == ["说话人 1", "说话人 2", "说话人 1"])
  #expect(turns.first?.words?.first?.t0 == 42.04)
  let duplicate = timeline.acceptAll(event, sentSeconds: 2)
  #expect(duplicate.isEmpty)
  let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: url) }
  let writer = try LiveTranscriptWriter(fileURL: url)
  for turn in turns { try await writer.append(turn) }
  try await writer.finish()
  #expect(try LiveTranscriptWriter.read(from: url) == turns)
  let line = try #require(turns.first)
  archive.append(Data(repeating: 0, count: 64000), source: .others, at: 42)
  let audio = try AVAudioPlayer(data: archive.wave(for: line))
  #expect((0.59...0.62).contains(audio.duration))
  #expect(throws: (any Error).self) { try archive.wave(for:
    .init(t0: 42, t1: 43, text: "", isFinal: true, source: .me)) }
}

@Test func captureAfterSettlingNotHoverOrContinuousMotion() {
  var detector = SlideChangeDetector()
  let page = [UInt8](repeating: 240, count: 1000)
  var pointer = page
  pointer[19] = 0
  var next = page
  for i in 0..<100 { next[i * 8] = 35 }
  #expect(detector.shouldSave(page, at: 0) == false)
  #expect(detector.shouldSave(page, at: 1) == true)
  #expect(detector.shouldSave(pointer, at: 6) == false)
  #expect(detector.shouldSave(next, at: 7) == false)
  #expect(detector.shouldSave(next, at: 8) == true)
  #expect(detector.shouldSave(next, at: 13) == false)
  #expect(detector.shouldSave(next, at: 14, manual: true) == true)
}

private final class FakeSystem: SystemAudioCapturing {
  func start(outputURL: URL, sessionEpochHostTime: UInt64, processIDs: [pid_t]?,
             bufferHandler: AudioPCMBufferHandler?) async throws {}
  func stop() async throws {}
  func rebuild() async throws {}
  func suspendForSleep() async throws {}
}
private final class FakeMic: MicrophoneAudioCapturing {
  let starts = Mutex(0)
  let permissions = Mutex(0)
  func requestPermission() async throws { permissions.withLock { $0 += 1 } }
  func start(target: MicrophoneInputTarget, outputURL: URL, sessionEpochHostTime: UInt64,
             bufferHandler: AudioPCMBufferHandler?, onStartStage: MicrophoneStartStageObserver?)
      async throws -> MicrophoneInputBinding {
    starts.withLock { $0 += 1 }
    return .init(device: target.device, route: .avCaptureSession, generation: 1)
  }
  func stop() async throws {}
  func drainCancelledStartAudio() async {}
  func setPaused(_ paused: Bool, at captureTime: TimeInterval) {}
  func rebuild(target: MicrophoneInputTarget) async throws -> MicrophoneInputBinding {
    throw CancellationError()
  }
}

@Test @MainActor func micIsOptInEvenAfterPauseAndNextMeeting() async throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let mic = FakeMic()
  let device = MicrophoneInputDevice(uid: .init(rawValue: "test"), captureID: .init(rawValue: "test"), objectID: 1, name: "Test")
  let snapshot = MicrophoneInputDirectorySnapshot(devices: [device], defaultInputUID: device.uid)
  let session = RecordingSession(store: MeetingStore(rootDirectory: root),
    systemAudioCapture: FakeSystem(), microphoneCapture: mic,
    inputDeviceMonitor: AudioInputDeviceMonitor(initialSnapshot: snapshot, readSnapshot: { snapshot }),
    completenessScan: { _ in }, diagnosticsRoot: root, diagnosticLedger: .init(disabled: true))
  #expect(await session.start(language: .auto, providers: []))
  #expect(session.isMicrophonePaused)
  await session.beginPause(cause: .manual)?.value
  #expect(await session.resumePause())
  #expect(mic.starts.withLock { $0 } == 0)
  #expect(mic.permissions.withLock { $0 } == 0)
  #expect(session.resumeMicrophone())
  for _ in 0..<100 where session.connectingMicrophone { try await Task.sleep(for: .milliseconds(10)) }
  #expect(mic.starts.withLock { $0 } == 1)
  #expect(!session.isMicrophonePaused)
  #expect(session.pauseMicrophone())
  await session.stop()
  #expect(await session.start(language: .auto, providers: []))
  #expect(session.isMicrophonePaused)
  #expect(mic.starts.withLock { $0 } == 1)
  await session.stop()
}

@Test func lateMicStartKeepsClipSmallAndSeekable() async throws {
  let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".m4a")
  defer { try? FileManager.default.removeItem(at: url) }
  let format = try #require(AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 1))
  let buffer = try #require(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 4800))
  buffer.frameLength = 4800
  buffer.floatChannelData![0].update(repeating: 0.02, count: 4800)
  let writer = try IncrementalM4AWriter(outputURL: url, inputFormat: format)
  for i in 0..<8 { try writer.append(buffer, at: 1800 + Double(i) / 10) }
  try await writer.finish()
  let player = try AVAudioPlayer(contentsOf: url)
  #expect(abs(player.duration - 0.8) < 0.04)
  player.currentTime = 1800.4 - 1800 - 0.08
  #expect(abs(player.currentTime - 0.32) < 0.02)
}

private final class ImportSocket: DoubaoSocket {
  enum Outcome { case turns, silence, rejection, interrupted }
  let outcome: Outcome
  let packetSizes = Mutex<[Int]>([])
  private let events = AsyncStream.makeStream(of: String.self)
  init(_ outcome: Outcome) { self.outcome = outcome }

  func send(_ text: String) async throws {
    let message = try #require(try JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any])
    switch message["type"] as? String {
    case "session.create":
      #expect(text.contains(#""delay":"high""#))
      #expect(text.contains(#""enable_speaker_info":true"#))
      events.continuation.yield(outcome == .rejection ? #"{"type":"error"}"# : #"{"type":"session.created"}"#)
    case "input_audio_buffer.append":
      let value = try #require(message["audio"] as? String)
      let packet = try #require(Data(base64Encoded: value))
      packetSizes.withLock { $0.append(packet.count) }
    case "session.close":
      if outcome == .turns || outcome == .interrupted {
        events.continuation.yield(#"""
        {"type":"conversation.item.input_audio_transcription.completed","item_id":"f1",
        "extension":{"segments":[{"speaker":"0","start_ms":0,"end_ms":130,"text":"明天开会。"},
        {"speaker":2,"start_ms":150,"end_ms":290,"text":"我来订会议室。"}]}}
        """#)
      }
      if outcome == .interrupted { events.continuation.finish() }
      else { events.continuation.yield(#"{"type":"session.closed"}"#) }
    default: Issue.record("unexpected command")
    }
  }
  func receive() async throws -> URLSessionWebSocketTask.Message {
    for await value in events.stream { return .string(value) }
    throw URLError(.networkConnectionLost)
  }
  func cancel() { events.continuation.finish() }
}

func importFixture(_ root: URL) throws -> URL {
  try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
  let url = root.appendingPathComponent("demo.wav")
  let format = try #require(AVAudioFormat(standardFormatWithSampleRate: 48_000, channels: 2))
  var settings = format.settings
  settings[AVLinearPCMIsNonInterleaved] = false
  let file = try AVAudioFile(forWriting: url, settings: settings)
  let buf = try #require(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 16800))
  buf.frameLength = buf.frameCapacity
  for channel in 0..<2 {
    for i in 0..<Int(buf.frameLength) {
      buf.floatChannelData![channel][i] = 0.2 * sin(2 * Float.pi * Float(i) / 100)
    }
  }
  try file.write(from: buf)
  return url
}

@Test func externalFileIsTranscribedOnceAndReadyForMinutes() async throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let source = try importFixture(root)
  let original = try Data(contentsOf: source)
  let store = MeetingStore(rootDirectory: root.appendingPathComponent("meetings"))
  let socket = ImportSocket(.turns)
  let recognizer = try DoubaoRecordingRecognizer(apiKey: "fake-import") { request in
    #expect(request.url?.path == "/api/v3/speech-to-text/realtime")
    #expect(request.value(forHTTPHeaderField: "X-Api-Key") == "fake-import")
    return socket
  }
  let record = try await ExternalRecordingImport.importRecording(
    .init(sourceFileURL: source, title: "演示", project: " 项目 A ", startedAt: .now),
    providers: [ExternalRecordingImport.speechBinding], meetingStore: store,
    recognizer: recognizer, progress: { _ in })
  let packets = socket.packetSizes.withLock { $0 }
  #expect(packets.first == 2560)
  #expect(packets.allSatisfy { $0 <= 2560 && $0 > 0 })
  #expect(packets.reduce(0, +) >= 10_000)
  #expect(try Data(contentsOf: source) == original)
  #expect(store.listMeetings().count == 1)
  #expect(record.metadata.importedRecording == true)
  #expect(record.metadata.project == "项目 A")
  #expect(record.metadata.status == .completed)
  #expect(record.metadata.postMeetingSystemRequestID == nil)
  #expect(!FileManager.default.fileExists(atPath: record.paths.microphoneAudio.path))
  #expect(try AVAudioFile(forReading: record.paths.systemAudio).processingFormat.sampleRate == 16000)
  #expect(try Data(contentsOf: record.paths.metadata).range(of: Data("fake-import".utf8)) == nil)
  let rows = try LiveTranscriptWriter.read(from: record.paths.liveTranscript)
  #expect(rows.map(\.speaker) == ["说话人 1", "说话人 2"])
  #expect(rows.last?.t0 == 0.15)
  let saved = try store.readTranscriptSnapshot(at: record.paths)
  #expect(saved.verifiedSource == .liveTranscript)
  #expect(saved.transcript?.contains("说话人 2") == true)
  var named = saved.metadata
  named.speakerNames = ["说话人 2": "周明"]
  try store.write(named, to: record.paths)
  let llm = OpenAICompatibleLLMClient(
    configuration: .init(baseURL: URL(string: "https://provider.example.com/v1")!, apiKey: "fake", model: "fixture-model"),
    transport: MockLLM(standard: false, minutes: true, textOnly: true), diagnosticsLedger: .init(disabled: true))
  let pipeline = PostMeetingPipeline(minutesClient: llm, meetingStore: store,
    dictionaryStore: DictionaryStore(fileURL: root.appendingPathComponent("dict.json")))
  let minutes = try await pipeline.regenerateMinutes(at: record.paths, languages: [.chinese])
  #expect(minutes.wroteMinutesFull)
}

@Test func importFailureDoesNotPublishOrTouchSource() async throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let source = try importFixture(root)
  let original = try Data(contentsOf: source)
  let store = MeetingStore(rootDirectory: root.appendingPathComponent("meetings"))
  let remoteProbe = await ExternalRecordingImport.probe(sourceFileURL: URL(string: "https://example.com/private.wav")!)
  #expect(remoteProbe == nil)
  for outcome in [ImportSocket.Outcome.rejection, .silence, .interrupted] {
    let recognizer = try DoubaoRecordingRecognizer(apiKey: "fake") { _ in ImportSocket(outcome) }
    do {
      _ = try await ExternalRecordingImport.importRecording(
        .init(sourceFileURL: source, title: "录音", startedAt: .now),
        providers: [], meetingStore: store, recognizer: recognizer, progress: { _ in })
      Issue.record("invalid session published")
    } catch {
      switch (outcome, error) {
      case (.rejection, DoubaoRealtimeProtocol.Failure.rejected),
           (.silence, ExternalRecordingImport.ImportError.noSpeech): break
      case (.interrupted, let failure as URLError): #expect(failure.code == .networkConnectionLost)
      default: Issue.record("unexpected failure \(error)")
      }
      #expect(store.listMeetings().isEmpty)
      #expect(try Data(contentsOf: source) == original)
    }
  }
}

@Test @MainActor func fileImportUsesExistingKeyAndCannotAutoRerun() async throws {
  let name = "test-import-" + UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: name))
  defer { defaults.removePersistentDomain(forName: name) }
  let settings = ProviderSettingsStore(defaults: defaults, secretStore: MemorySecrets())
  settings.selectProvider(id: DoubaoRealtimeEngine.providerID, for: .liveTranscriber)
  let id = try #require(settings.selection(for: .liveTranscriber)?.channelID)
  try settings.saveSecret("example", slot: .apiKey, forChannel: #require(settings.configuration.channel(id: id)))
  #expect(try settings.loadSecret(slot: .apiKey, for: ExternalRecordingImport.speechBinding) == "example")
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let source = try importFixture(root)
  let store = MeetingStore(rootDirectory: root.appendingPathComponent("meetings"))
  let tasks = PostMeetingTaskCoordinator(meetingStore: store, importAPIKey: { nil }, postMeetingMode: { .liveTranscript })
  let request = ExternalRecordingImport.Request(sourceFileURL: source, title: "导入", startedAt: Date())
  #expect(tasks.startImport(request))
  #expect(!tasks.startImport(request))
  #expect(!tasks.hasPipelineResolver)
  for _ in 0..<100 where tasks.isImporting { try await Task.sleep(for: .milliseconds(10)) }
  #expect(tasks.importError?.contains("API Key") == true)
  #expect(store.listMeetings().isEmpty)
}

@Test func cancelImportWhileStreamingDoesNotKeepPartialMeeting() async throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let source = try importFixture(root)
  let store = MeetingStore(rootDirectory: root.appendingPathComponent("meetings"))
  let socket = ImportSocket(.turns)
  let recognizer = try DoubaoRecordingRecognizer(apiKey: "fake") { _ in socket }
  let task = Task {
    try await ExternalRecordingImport.importRecording(
      .init(sourceFileURL: source, title: "取消录音", startedAt: .now),
      providers: [], meetingStore: store, recognizer: recognizer, progress: { _ in
        withUnsafeCurrentTask { $0?.cancel() }
      })
  }
  if case .success = await task.result { Issue.record("cancelled import was published") }
  #expect(socket.packetSizes.withLock { $0.count } == 1)
  #expect(store.listMeetings().isEmpty)
  #expect(FileManager.default.fileExists(atPath: source.path))
}

final class MockFileASR: HTTPTransport {
  struct State {
    var uploads = 0
    var checks = 0
    var id: String?
    var bodyFile: URL?
  }
  let state = Mutex(State())
  let deny: Bool
  init(deny: Bool = false) { self.deny = deny }

  func lines(for request: URLRequest) async throws -> (AsyncThrowingStream<String, Error>, HTTPURLResponse) {
    Issue.record("Unexpected streaming request")
    throw CancellationError()
  }
  func upload(for request: URLRequest, fromFile fileURL: URL) async throws -> (Data, HTTPURLResponse) {
    let url = try #require(request.url)
    #expect(url.absoluteString == "https://openspeech.bytedance.com/api/v3/auc/bigmodel/submit")
    #expect(request.value(forHTTPHeaderField: "X-Api-Key") == "test-key")
    #expect(request.value(forHTTPHeaderField: "X-Api-Resource-Id") == "volc.seedasr.auc")
    let id = try #require(request.value(forHTTPHeaderField: "X-Api-Request-Id"))
    let body = try Data(contentsOf: fileURL)
    #expect(body.range(of: Data("test-key".utf8)) == nil)
    let json = try #require(try JSONSerialization.jsonObject(with: body) as? [String: Any])
    let audio = try #require(json["audio"] as? [String: String])
    #expect(audio["url"] == nil)
    #expect(audio["format"] == "m4a")
    let encoded = try #require(audio["data"])
    #expect(Data(base64Encoded: encoded)?.isEmpty == false)
    let params = try #require(json["request"] as? [String: Any])
    #expect(params["enable_speaker_info"] as? Bool == true)
    #expect(params["show_utterances"] as? Bool == true)
    state.withLock { $0.uploads += 1; $0.id = id; $0.bodyFile = fileURL }
    let response = try #require(HTTPURLResponse(url: url, statusCode: deny ? 403 : 200, httpVersion: nil,
      headerFields: ["X-Api-Status-Code": deny ? "45000030" : "20000000"]))
    return (Data("{}".utf8), response)
  }
  func data(for request: URLRequest) async throws -> (Data, HTTPURLResponse) {
    let url = try #require(request.url)
    #expect(url.path == "/api/v3/auc/bigmodel/query")
    #expect(request.value(forHTTPHeaderField: "X-Api-Resource-Id") == "volc.seedasr.auc")
    let state = self.state.withLock { $0.checks += 1; return $0 }
    if let id = state.id { #expect(id == request.value(forHTTPHeaderField: "X-Api-Request-Id")) }
    let status = state.id == nil ? "45000092" : (state.checks == 1 ? "20000001" : "20000000")
    let response = try #require(HTTPURLResponse(url: url, statusCode: 200, httpVersion: nil,
      headerFields: ["X-Api-Status-Code": status]))
    return (Data(#"""
    {"result":{"utterances":[
      {"start_time":0,"end_time":105,"text":"讨论","additions":{"speaker":"8"}},
      {"start_time":111,"end_time":205,"text":"通过","additions":{"speaker":3}},
      {"start_time":210,"end_time":315,"text":"好","additions":{"speaker":8}}
    ]}}
    """#.utf8), response)
  }
}

@Test func fileModelSubmitsOnceAndNeverRerunsAfterMeeting() async throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let file = try importFixture(root)
  let store = MeetingStore(rootDirectory: root.appendingPathComponent("library"))
  let api = MockFileASR()
  let recognizer = try DoubaoFileRecognition(apiKey: "test-key", transport: api, interval: .zero)
  let request = ExternalRecordingImport.Request(sourceFileURL: file, title: "file", startedAt: Date())
  #expect(request.method == .file)
  let record = try await ExternalRecordingImport.importRecording(
    request, providers: [ExternalRecordingImport.fileBinding], meetingStore: store,
    recognizer: recognizer, progress: { _ in })
  let state = api.state.withLock { $0 }
  #expect(state.uploads == 1)
  #expect(state.checks == 2)
  let url = try #require(state.bodyFile)
  #expect(!FileManager.default.fileExists(atPath: url.path))
  let rows = try LiveTranscriptWriter.read(from: record.paths.liveTranscript)
  #expect(rows.map(\.speaker) == ["说话人 1", "说话人 2", "说话人 1"])
  #expect(rows.last?.t1 == 0.315)
  #expect(try store.verifiedTranscriptSource(at: record.paths) == .cloudBatch)
  #expect(record.metadata.transcriptSource?.model == "volc.seedasr.auc")
  #expect(record.metadata.postMeetingSystemRequestID == nil)
  #expect(try store.readTranscriptSnapshot(at: record.paths).hasUnfinishedCloudTranscription == false)
  #expect(store.listMeetings().count == 1)
}

@Test func fileAccessCheckHasNoUploadAndDenialHasNoFallback() async throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let file = try importFixture(root)
  let api = MockFileASR(deny: true)
  let recognizer = try DoubaoFileRecognition(apiKey: "test-key", transport: api, interval: .zero)
  try await recognizer.verify()
  #expect(api.state.withLock { $0.uploads == 0 && $0.checks == 1 })
  let store = MeetingStore(rootDirectory: root.appendingPathComponent("library"))
  do {
    _ = try await ExternalRecordingImport.importRecording(
      .init(sourceFileURL: file, title: "rejection", startedAt: Date()),
      providers: [], meetingStore: store, recognizer: recognizer, progress: { _ in })
    Issue.record("rejected file accepted")
  } catch DoubaoFileRecognition.Failure.denied {
    #expect(store.listMeetings().isEmpty)
    #expect(api.state.withLock { $0.uploads == 1 && $0.checks == 1 })
  }
}

@Test func base64FileUploadHandlesBlockBoundary() throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
  defer { try? FileManager.default.removeItem(at: root) }
  let raw = root.appendingPathComponent("audio")
  let json = root.appendingPathComponent("upload")
  let original = Data(repeating: 0xfb, count: 384 * 1024 + 19)
  try original.write(to: raw)
  try DoubaoFileRecognition.encodeBody(raw, to: json)
  let body = try #require(try JSONSerialization.jsonObject(with: Data(contentsOf: json)) as? [String: Any])
  let audio = try #require(body["audio"] as? [String: String])
  #expect(Data(base64Encoded: audio["data"] ?? "") == original)
}

@Test @MainActor func configureProviderAndAssignTasksWithoutChangingVoice() async throws {
  let name = "provider-sandbox-" + UUID().uuidString
  let prefs = try #require(UserDefaults(suiteName: name))
  defer { prefs.removePersistentDomain(forName: name) }
  let secrets = MemorySecrets()
  let settings = ProviderSettingsStore(defaults: prefs, secretStore: secrets)
  let voice = settings.binding(for: .liveTranscriber)
  let before = settings.configuration.channels.count
  let channel = try settings.createChannel(name: "测试", providerID: "custom-openai-compatible",
    baseURL: "https://provider.example.com/v1", supportedRoles: [.liveSummaryLLM, .minutesLLM],
    availableModels: ["a", "b"], apiKey: "fixture-key")
  #expect(settings.configuration.channels.count == before + 1)
  #expect(settings.hasSecret(slot: .apiKey, forChannel: channel))
  let lanes: [LLMLane] = [.fastSummary, .slowSummary, .minutes]
  try settings.assignModel("b", channelID: channel.id, to: lanes)
  #expect(lanes.allSatisfy { settings.selection(for: $0)?.model == "b" })
  try settings.assignModel("a", channelID: channel.id, to: [.fastSummary])
  #expect(settings.selection(for: .slowSummary)?.model == "b")
  #expect(settings.binding(for: .liveTranscriber) == voice)
  let snapshot = settings.configuration
  #expect(throws: ProviderChannelError.self) { try settings.assignModel("missing", channelID: channel.id, to: lanes) }
  #expect(settings.configuration == snapshot)
  let once = try #require(prefs.data(forKey: "provider-configuration"))
  #expect(once.range(of: Data("fixture-key".utf8)) == nil)
  _ = try settings.makeLLMClient(forChannel: channel, model: "a", draftKey: "draft-key")
  #expect(settings.secretSuffix(slot: .apiKey, forChannel: channel) == "-key")
  #expect(settings.postMeetingTranscriptionMode == .liveTranscript)
}

private final class LockedTestKeychain: SecurityItemAccess {
  let attempts = Mutex(0)
  let allow = Mutex(false)
  let onMain = Mutex(false)
  func copyMatching(_ query: CFDictionary, _ result: UnsafeMutablePointer<CFTypeRef?>?) -> OSStatus {
    if Thread.isMainThread { onMain.withLock { $0 = true } }
    attempts.withLock { $0 += 1 }
    guard allow.withLock({ $0 }) else { return errSecUserCanceled }
    result?.pointee = try? JSONEncoder().encode([DoubaoSpeechSynthesis.account: "voice-fake-5678"]) as NSData
    return errSecSuccess
  }
  func copyMatchingNonInteractive(_ query: CFDictionary, _ result: UnsafeMutablePointer<CFTypeRef?>?) -> OSStatus {
    if Thread.isMainThread { onMain.withLock { $0 = true } }
    let account = (query as NSDictionary)[kSecAttrAccount] as? String
    return account == KeychainStore.bundleAccount ? errSecInteractionNotAllowed : errSecItemNotFound
  }
  func update(_ query: CFDictionary, _ attributes: CFDictionary) -> OSStatus { errSecUnimplemented }
  func add(_ attributes: CFDictionary, _ result: UnsafeMutablePointer<CFTypeRef?>?) -> OSStatus { errSecUnimplemented }
  func delete(_ query: CFDictionary) -> OSStatus { errSecUnimplemented }
}

@Test @MainActor func lockedSettingsHaveNoAutomaticPromptsAndCanRetry() async throws {
  let name = "test-fishmeeting-" + UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: name))
  defer { defaults.removePersistentDomain(forName: name) }
  let api = LockedTestKeychain()
  let store = ProviderSettingsStore(defaults: defaults, secretStore: KeychainStore(service: name, security: api))
  let initial = store.configuration
  await #expect(throws: KeychainError.self) { try await store.settingsKeySummary() }
  #expect(api.attempts.withLock { $0 } == 0)
  await #expect(throws: KeychainError.self) { try await store.settingsKeySummary(requestAccess: true) }
  #expect(api.attempts.withLock { $0 } == 1)
  api.allow.withLock { $0 = true }
  let summary = try await store.settingsKeySummary(requestAccess: true)
  #expect(summary.voice == "5678")
  #expect(summary.speech == nil)
  let again = try await store.settingsKeySummary()
  #expect(again.voice == "5678")
  #expect(api.attempts.withLock { $0 } == 2)
  #expect(!api.onMain.withLock { $0 })
  #expect(initial == store.configuration)
}

@Test @MainActor func settingsSnapshotMatchesRuntimeSpeechAccount() async throws {
  let name = "test-fishmeeting-" + UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: name))
  defer { defaults.removePersistentDomain(forName: name) }
  let store = ProviderSettingsStore(defaults: defaults, secretStore: MemorySecrets())
  store.selectProvider(id: DoubaoRealtimeEngine.providerID, for: .liveTranscriber)
  let id = try #require(store.selection(for: .liveTranscriber)?.channelID)
  try store.saveSecret("fake-voice-1234", slot: .apiKey, for: ExternalRecordingImport.speechBinding)
  let summary = try await store.settingsKeySummary()
  #expect(summary.speech == "1234")
  #expect(summary.channels[id] == "1234")
  #expect(summary.voice == nil)
}
