import Foundation

/// Seed-TTS 3.0 uses JSONL, not the v2 SSE protocol. Keep the audio in memory.
public enum DoubaoSpeechSynthesis {
  public static let voicePreference = "doubao.tts.voice"
  public static let speedPreference = "doubao.tts.speed"
  public static let defaultVoice = "multi_female_tuanzi_v3_uranus_bigtts"
  public static let account = "doubao.tts.v3.apiKey"

  public enum Failure: LocalizedError {
    case missingKey, invalidVoice, malformed, rejected(Int), tooLarge
    public var errorDescription: String? {
      switch self {
      case .missingKey: return "请先在「设置 → 模型与服务 → 纪要朗读」保存豆包语音 API Key。"
      case .invalidVoice: return "请填写有效的豆包语音合成 3.0 音色 ID。"
      case .malformed: return "未收到完整音频，请检查音色权限或重试。"
      case .rejected(let code): return "豆包朗读请求失败（HTTP \(code)），请检查密钥、音色和服务额度。"
      case .tooLarge: return "朗读音频超出单段大小限制。"
      }
    }
  }

  public static func paragraphs(_ text: String) -> [String] {
    let clean = text.replacingOccurrences(of: #"\[([^\]]+)\]\([^)]+\)"#, with: "$1", options: .regularExpression)
      .replacingOccurrences(of: #"(?m)^[ \t]*[#>•\-]+[ \t]*|\*\*|__|\x60"#, with: "", options: .regularExpression)
      .replacingOccurrences(of: "|", with: " ")
      .trimmingCharacters(in: .whitespacesAndNewlines)
    var rest = clean[...]
    var chunks: [String] = []
    while !rest.isEmpty {
      let prefix = rest.prefix(320)
      let end: String.Index
      if prefix.endIndex != rest.endIndex,
        let split = prefix.lastIndex(where: { "。？！.!?；\n".contains($0) }),
        prefix.distance(from: prefix.startIndex, to: split) > 90
      {
        end = prefix.index(after: split)
      } else {
        end = prefix.endIndex
      }
      let chunk = rest[..<end].trimmingCharacters(in: .whitespacesAndNewlines)
      if !chunk.isEmpty { chunks.append(chunk) }
      rest = rest[end...]
    }
    return chunks
  }

  static func request(text: String, voice: String, speed: Double, key: String,
                      options: DoubaoVoiceOptions = .init()) throws -> URLRequest {
    let voice = voice.trimmingCharacters(in: .whitespacesAndNewlines)
    guard voice.range(of: #"^[a-zA-Z0-9_-]{1,180}$"#, options: .regularExpression) != nil,
      let url = URL(string: "https://voice.cn-beijing.volces.com/api/v3/text-to-speech/\(voice)/streaming")
    else { throw Failure.invalidVoice }
    let key = key.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !key.isEmpty else { throw Failure.missingKey }
    var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 60)
    request.httpMethod = "POST"
    request.setValue(key, forHTTPHeaderField: "X-Api-Key")
    request.setValue(UUID().uuidString, forHTTPHeaderField: "X-Request-Id")
    request.setValue("application/json", forHTTPHeaderField: "Content-Type")
    request.httpBody = try JSONSerialization.data(withJSONObject: [
      "text": text, "model_id": "doubao-seed-tts-3.0",
      "language_code": options.language.rawValue,
      "output_format": ["format": "mp3", "sample_rate": options.sampleRate.rawValue],
      "voice_settings": [
        "speed": min(2, max(0.5, speed)), "volume": min(2, max(0.5, options.volume)),
        "pitch": min(12, max(-12, options.pitch)), "fidelity_boost": options.qualityFirst,
      ] as [String: Any],
      "enable_subtitle": false, "enable_inline_tag": false,
    ])
    return request
  }

  struct AudioResponse {
    private(set) var audio = Data()
    mutating func append(_ line: String) throws -> Bool {
      if line.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return false }
      guard let event = try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any]
      else { throw Failure.malformed }
      switch event["event"] as? String {
      case "audio":
        guard let value = event["audio"] as? String, let chunk = Data(base64Encoded: value)
        else { throw Failure.malformed }
        guard audio.count + chunk.count <= 16 * 1024 * 1024 else { throw Failure.tooLarge }
        audio.append(chunk)
      case "final":
        guard !audio.isEmpty, event["reason"] as? String == "TTS_STREAM_FINAL_REASON_CLOSED"
        else { throw Failure.malformed }
        return true
      case "error": throw Failure.malformed
      default: break
      }
      return false
    }
  }

  public static func synthesize(_ text: String, voice: String, speed: Double, key: String,
                                options: DoubaoVoiceOptions = .init()) async throws -> Data {
    let request = try request(text: text, voice: voice, speed: speed, key: key, options: options)
    let session = URLSession(configuration: .ephemeral, delegate: DoubaoNoRedirect(), delegateQueue: nil)
    defer { session.invalidateAndCancel() }
    let (bytes, response) = try await session.bytes(for: request)
    let code = (response as? HTTPURLResponse)?.statusCode ?? 0
    guard code == 200 else { throw Failure.rejected(code) }
    var result = AudioResponse()
    for try await line in bytes.lines {
      try Task.checkCancellation()
      if try result.append(line) { return result.audio }
    }
    throw Failure.malformed
  }
}

final class DoubaoNoRedirect: NSObject, URLSessionTaskDelegate {
  func urlSession(
    _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
    newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void
  ) {
    completionHandler(nil)
  }
}
