import AVFAudio
import Foundation
import Synchronization
import Testing
@testable import FishMeetingCore

private typealias LiveWire = DoubaoRealtimeProtocol

@Test func missingWordTimesPreservePartialFinalAndValidWords() throws {
  let partial = try LiveWire.Event.parse(.string(#"""
  {"type":"conversation.item.input_audio_transcription.partial","item_id":"i",
   "partial_transcript":"周五见","words":[{"text":"周","start_ms":0,"end_ms":120},{"text":"五","end_ms":240}]}
  """#))
  var report = DoubaoConnectionReport(originMS: 0, replayMS: 0)
  report.observe(partial)
  #expect(report.firstInvalidWordIndex == 1)
  #expect(report.firstInvalidInPartial == true)
  #expect(report.missingStart == 1)
  var timeline = LiveWire.Timeline(source: .others, origin: 20)
  #expect(timeline.accept(partial, sentSeconds: 0.3)?.text == "周五见")
  let final = try LiveWire.Event.parse(.string(#"""
  {"type":"conversation.item.input_audio_transcription.completed","item_id":"i",
   "transcript":"周五见。","words":[{"text":"周","start_ms":0,"end_ms":120},
     {"text":"五","start_ms":null,"end_ms":240},null,{},{"text":"见","start_ms":240,"end_ms":360}],
   "extension":{"segments":[{"text":"周五见。","start_ms":0,"end_ms":360,"speaker":0}]}}
  """#))
  let accepted = timeline.accept(final, sentSeconds: 0.5)
  let row = try #require(accepted)
  #expect(row.isFinal && row.text == "周五见。")
  #expect(row.words?.map(\.text) == ["周", "见"])
  #expect(row.speaker == "说话人 1")
  #expect(timeline.accept(final, sentSeconds: 0.6) == nil)
}

@Test func malformedDiarizationFallsBackToWholeText() throws {
  var timeline = LiveWire.Timeline(source: .others, origin: 12)
  let event = try LiveWire.Event.decode(.string(#"""
  {"type":"conversation.item.input_audio_transcription.completed","item_id":"a",
   "transcript":"一二三","extension":{"segments":[{"text":"一","speaker":"1","start_ms":0,"end_ms":200},
     {"text":"二","end_ms":400},{"text":"三","start_ms":400,"end_ms":600}]}}
  """#))
  let rows = timeline.acceptAll(event, sentSeconds: 0.6)
  #expect(rows.map(\.text) == ["一二三"])
  #expect(rows.first?.speaker == nil)
  #expect(rows.first?.t1 == 12.6)
}

@Test func replayWindowRewindsOnlyUnconfirmedSamplesAndBoundsMemory() throws {
  var w = DoubaoAudioWindow(origin: 15, rate: 16000)
  #expect(w.append(Data(repeating: 1, count: 2560)) == false)
  let first = try #require(w.packet(allowTail: false))
  w.sent(first)
  #expect(w.append(Data(repeating: 2, count: 2560)) == false)
  let second = try #require(w.packet(allowTail: false))
  w.sent(second)
  w.acknowledge(through: 15.08)
  w.rewind()
  #expect(w.replayMS == 80 && w.nextTime == 15.08)
  #expect(w.packet(allowTail: false) == second)
  let overflow = w.append(Data(count: 16000 * 2 * 61))
  #expect(overflow)
  #expect(w.available == 16000 * 60)
}

@Test func voiceEvidenceSurvivesReorderedIDsAndProviderSplits() {
  var profiles = LiveSpeakerResolver.Profiles()
  var c1 = LiveSpeakerResolver.Channel()
  let a: [Float] = [1, 0]
  let b: [Float] = [0, 1]
  #expect(profiles.resolve("1", embedding: a, channel: &c1) == "说话人 1")
  #expect(profiles.resolve("2", embedding: b, channel: &c1) == "说话人 2")
  #expect(profiles.resolve("9", embedding: a, channel: &c1) == "说话人 1")
  for _ in 0..<48 {
    var fresh = LiveSpeakerResolver.Channel()
    #expect(profiles.resolve("1", embedding: nil, channel: &fresh) == nil)
    #expect(profiles.resolve("1", embedding: b, channel: &fresh) == "说话人 2")
    #expect(profiles.resolve("2", embedding: a, channel: &fresh) == "说话人 1")
    #expect(profiles.resolve("3", embedding: [0.71, 0.71], channel: &fresh) == nil)
    #expect(profiles.resolve("1", embedding: nil, channel: &fresh) == "说话人 2")
  }
}

private final class InterruptedSpeechSocket: DoubaoSocket {
  let first: Bool
  let payload = Mutex(Data())
  let messages = AsyncStream.makeStream(of: String.self)
  let failOnClose: Bool

  init(first: Bool, failOnClose: Bool) {
    self.first = first
    self.failOnClose = failOnClose
  }

  func send(_ text: String) async throws {
    let object = try #require(JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any])
    switch object["type"] as? String {
    case "session.create":
      messages.continuation.yield(#"{"type":"session.created","session":{"id":"untrusted-response"}}"#)
    case "input_audio_buffer.append":
      let bytes = try #require(Data(base64Encoded: object["audio"] as? String ?? ""))
      let offset = payload.withLock { $0.append(bytes); return $0.count }
      if first && offset == 2560 {
        messages.continuation.yield(#"{"type":"conversation.item.input_audio_transcription.completed","item_id":"a","transcript":"private-first","extension":{"segments":[{"start_ms":0,"end_ms":80,"text":"private-first"}]}}"#)
      }
      if first && !failOnClose && offset == 7680 { throw URLError(.networkConnectionLost) }
    case "session.close":
      if first && failOnClose { messages.continuation.finish(); return }
      messages.continuation.yield(#"{"type":"conversation.item.input_audio_transcription.completed","item_id":"a","transcript":"private-second","words":[{"text":"untrusted","end_ms":10}]}"#)
      messages.continuation.yield(#"{"type":"session.closed"}"#)
    default: Issue.record("Unexpected message")
    }
  }

  func receive() async throws -> URLSessionWebSocketTask.Message {
    for await value in messages.stream { return .string(value) }
    throw URLError(.networkConnectionLost)
  }

  func cancel() { messages.continuation.finish() }
}

@Test(arguments: [true, false])
func interruptedSenderReplaysInFlightAudioAndTailOnce(failOnClose: Bool) async throws {
  let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: dir) }
  let ledger = DiagnosticEventLedger(rootDirectory: dir)
  let sockets = Mutex([InterruptedSpeechSocket]())
  let engine = try DoubaoRealtimeEngine(apiKey: "fake-private-key", meetingHash: "aabbcc", ledger: ledger) { _ in
    sockets.withLock { items in
      let next = InterruptedSpeechSocket(first: items.isEmpty, failOnClose: failOnClose)
      items.append(next)
      return next
    }
  }
  try await engine.start(language: .auto)
  let format = try #require(AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16000,
                                        channels: 1, interleaved: false))
  func submit(_ n: Int, frames: Int) throws {
    let pcm = try #require(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(frames)))
    pcm.frameLength = pcm.frameCapacity
    pcm.int16ChannelData![0].update(repeating: Int16(n), count: frames)
    try engine.feed(pcm, source: .others, at: 12 + Double(n) * 0.08)
  }
  var it = engine.results.makeAsyncIterator()
  try submit(0, frames: 1280)
  let first = await it.next()
  #expect(first?.text == "private-first")
  try submit(1, frames: 1280)
  try submit(2, frames: 1280)
  try submit(3, frames: 160)
  await engine.stop()
  let second = await it.next()
  #expect(second?.text == "private-second")
  #expect(second?.t0 == 12.08)
  #expect(abs((second?.t1 ?? 0) - 12.25) < 0.0001)
  #expect(await it.next() == nil)
  let opened = sockets.withLock { $0 }
  #expect(opened.count == 2)
  let retry = try #require(opened.last)
  let audio = retry.payload.withLock { $0 }
  try #require(audio.count == 5440)
  #expect(audio.first == 1 && audio[2560] == 2 && audio[5120] == 3)
  let events = ledger.events()
  #expect(events.contains { $0.event == "asr.interrupted" && $0.fields.liveASR?.networkCode == -1005 })
  #expect(events.contains { $0.event == "asr.opened" && ($0.fields.liveASR?.replayMS ?? 0) > 0 })
  #expect(events.contains { $0.event == "asr.wordTimingFallback" })
  #expect(events.contains { $0.event == "asr.recovered" })
  #expect(events.allSatisfy { $0.fields.meetingHash == "aabbcc" })
  let json = String(decoding: try JSONEncoder().encode(events), as: UTF8.self)
  #expect(!json.contains("private") && !json.contains("untrusted"))
}

@Test func emptyFinalUsesOnlyMatchingSubstantiveDraft() throws {
  var timeline = LiveWire.Timeline(source: .others, origin: 11)
  func partial(_ id: String, _ text: String) throws -> LiveWire.Event {
    try LiveWire.Event.parse(.string(#"{"type":"conversation.item.input_audio_transcription.partial","item_id":"\#(id)","partial_transcript":"\#(text)"}"#))
  }
  func end(_ id: String) throws -> LiveWire.Event {
    try LiveWire.Event.parse(.string(#"{"type":"conversation.item.input_audio_transcription.completed","item_id":"\#(id)","transcript":""}"#))
  }
  _ = timeline.accept(try partial("a", "周五上线"), sentSeconds: 1)
  _ = timeline.accept(try partial("a", "周五上线，先安排测试"), sentSeconds: 2)
  let result = timeline.accept(try end("a"), sentSeconds: 3)
  #expect(result?.isFinal == true && result?.text == "周五上线，先安排测试")
  #expect(result?.speaker == nil && result?.t0 == 11 && result?.t1 == 14)
  #expect(timeline.recoveredDraft && !timeline.hasPendingSpeech)
  let duplicate = timeline.accept(try end("a"), sentSeconds: 3)
  #expect(duplicate == nil)
  _ = timeline.accept(try partial("b", "这是下一段话"), sentSeconds: 4)
  let unrelated = timeline.accept(try end("c"), sentSeconds: 6)
  #expect(unrelated == nil && timeline.emptySpeech && timeline.hasPendingSpeech)
  _ = timeline.accept(try partial("d", "嗯"), sentSeconds: 7)
  let filler = timeline.accept(try end("d"), sentSeconds: 8)
  #expect(filler == nil && !timeline.recoveredDraft)
}

@Test func recoveredDraftNeedsVoiceMatchAndRealNewSpeakerStillGetsANumber() {
  var profiles = LiveSpeakerResolver.Profiles()
  var first = LiveSpeakerResolver.Channel()
  var resumed = LiveSpeakerResolver.Channel()
  #expect(profiles.resolve("0", embedding: [1, 0, 0], channel: &first) == "说话人 1")
  #expect(profiles.resolve("1", embedding: [0, 1, 0], channel: &first) == "说话人 2")
  #expect(profiles.resolve("", embedding: [0, 0, 1], channel: &resumed) == nil)
  #expect(profiles.resolve("", embedding: [0, 1, 0], channel: &resumed) == "说话人 2")
  #expect(profiles.resolve("0", embedding: [0, 0, 1], channel: &resumed) == "说话人 3")
  #expect(profiles.resolve("0", embedding: nil, channel: &resumed) == "说话人 3")
  #expect(resumed.counts == .init(created: 1, matchedByVoice: 1, reusedOnSocket: 1, uncertain: 1))
}
