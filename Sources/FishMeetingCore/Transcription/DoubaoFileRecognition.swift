import Foundation

protocol RecordingFileRecognizing: Sendable {
  var jobID: String? { get }
  func recognize(_ audio: URL, progress: @escaping ExternalRecordingImport.Progress) async throws -> [TranscriptSegment]
}

extension DoubaoRecordingRecognizer: RecordingFileRecognizing {
  var jobID: String? { nil }
}

/// AUC 2.0 accepts an inline Base64 audio.data submission. No public URL or bucket is involved.
/// Each confirmed file gets exactly one submit. Only status queries can be retried.
struct DoubaoFileRecognition: RecordingFileRecognizing {
  static let resource = "volc.seedasr.auc"
  private let id = UUID().uuidString
  var jobID: String? { id }
  private let key: String
  private let keywords: [String]
  private let options: DoubaoFileOptions
  private let transport: (any HTTPTransport)?
  private let interval: Duration

  init(apiKey: String, options: DoubaoFileOptions = .init(), keywords: [String] = [],
       transport: (any HTTPTransport)? = nil, interval: Duration = .seconds(3)) throws {
    key = apiKey.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !key.isEmpty else { throw DoubaoRealtimeProtocol.Failure.missingKey }
    self.keywords = keywords
    self.options = options
    self.transport = transport
    self.interval = interval
  }

  enum Failure: LocalizedError {
    case denied, invalidAudio, busy, failed, timeout
    var errorDescription: String? {
      switch self {
      case .denied: return "请在「模型与服务 → 录音导入」检查豆包 API Key 和录音文件识别 2.0 权限。"
      case .invalidAudio: return "文件过长或格式不支持。可分段导入，或选择流式识别。"
      case .busy: return "录音文件识别服务繁忙或额度不足，请稍后重试。"
      case .failed: return "火山引擎未能完成录音识别。已保留原文件，未重复提交。"
      case .timeout: return "等待录音识别结果超时。任务可能仍在处理，请先核对火山引擎用量。"
      }
    }
  }

  private static func session() -> URLSession {
    URLSession(configuration: .ephemeral, delegate: DoubaoNoRedirect(), delegateQueue: nil)
  }

  private func provider(using transport: any HTTPTransport) -> VolcengineBatchTranscriptionProvider {
    .init(configuration: .init(authentication: .apiKey(key), resourceID: Self.resource),
          transport: transport, diagnosticsLedger: .init(disabled: true))
  }

  func verify() async throws {
    let session = Self.session()
    defer { session.finishTasksAndInvalidate() }
    try await provider(using: transport ?? URLSessionHTTPTransport(session: session)).verifyCredentials()
  }

  // Encoding a five-hour file as one JSON string would hold several large copies simultaneously.
  // Stream whole Base64 triplets to a private, short-lived request file instead.
  static func encodeBody(_ audio: URL, to url: URL, options: DoubaoFileOptions = .init(),
                         keywords: [String] = []) throws {
    let source = try FileHandle(forReadingFrom: audio)
    defer { try? source.close() }
    guard FileManager.default.createFile(atPath: url.path, contents: nil,
      attributes: [.posixPermissions: 0o600]) else { throw CocoaError(.fileWriteUnknown) }
    let target = try FileHandle(forWritingTo: url)
    defer { try? target.close() }
    var request = options.request
    if !keywords.isEmpty {
      let terms = keywords.prefix(5000).map { ["word": $0] }
      let context = try JSONSerialization.data(withJSONObject: ["hotwords": terms])
      request["corpus"] = ["context": String(decoding: context, as: UTF8.self)]
    }
    let parameters = try JSONSerialization.data(withJSONObject: request)
    try target.write(contentsOf: Data(#"{"user":{"uid":"meeting-companion"},"request":"#.utf8))
    try target.write(contentsOf: parameters)
    try target.write(contentsOf: Data(#","audio":{"format":"m4a","data":""#.utf8))
    var remainder = Data()
    while let block = try source.read(upToCount: 384 * 1024), !block.isEmpty {
      try Task.checkCancellation()
      remainder.append(block)
      let whole = remainder.count - remainder.count % 3
      try target.write(contentsOf: remainder.prefix(whole).base64EncodedData())
      remainder = Data(remainder.dropFirst(whole))
    }
    try target.write(contentsOf: remainder.base64EncodedData())
    try target.write(contentsOf: Data("\"}}".utf8))
  }

  private func submit(_ audio: URL, using transport: any HTTPTransport) async throws {
    var request = URLRequest(url: URL(string: "https://openspeech.bytedance.com/api/v3/auc/bigmodel/submit")!,
                             cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 180)
    request.httpMethod = "POST"
    request.setValue("application/json", forHTTPHeaderField: "Content-Type")
    request.setValue(key, forHTTPHeaderField: "X-Api-Key")
    request.setValue(Self.resource, forHTTPHeaderField: "X-Api-Resource-Id")
    request.setValue(id, forHTTPHeaderField: "X-Api-Request-Id")
    request.setValue("-1", forHTTPHeaderField: "X-Api-Sequence")
    let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: file) }
    try Self.encodeBody(audio, to: file, options: options, keywords: keywords)
    try Task.checkCancellation()
    let (_, response) = try await transport.upload(for: request, fromFile: file)
    let code = response.value(forHTTPHeaderField: "X-Api-Status-Code")
    if [401, 403].contains(response.statusCode) || code == "45000030" { throw Failure.denied }
    if response.statusCode == 429 { throw Failure.busy }
    if response.statusCode == 413 { throw Failure.invalidAudio }
    guard (200..<300).contains(response.statusCode), code == "20000000" else { throw Failure.failed }
  }

  func recognize(_ audio: URL, progress: @escaping ExternalRecordingImport.Progress) async throws -> [TranscriptSegment] {
    let session = Self.session()
    defer { session.finishTasksAndInvalidate() }
    let client = transport ?? URLSessionHTTPTransport(session: session)
    let api = provider(using: client)
    await progress(.uploading)
    try await submit(audio, using: client)
    await progress(.recognizing)
    let deadline = ContinuousClock.now + .seconds(3 * 3600)
    var failures = 0
    var polls = 0
    while ContinuousClock.now < deadline {
      try Task.checkCancellation()
      try await Task.sleep(for: polls < 5 ? interval : max(interval, .seconds(10)))
      polls += 1
      let state: BatchTranscriptionStatus
      do {
        state = try await api.status(for: .init(id: id))
        failures = 0
      } catch {
        try Task.checkCancellation()
        failures += 1
        if failures > 4 { throw Failure.failed }
        continue
      }
      switch state {
      case .processing, .pending: continue
      case .failed: throw Failure.failed
      case .completed(let rows):
        var labels: [String: String] = [:]
        let result = rows.sorted { $0.t0 < $1.t0 }.compactMap { row -> TranscriptSegment? in
          let text = row.text.split(whereSeparator: \.isNewline).joined(separator: " ")
            .trimmingCharacters(in: .whitespacesAndNewlines)
          guard !text.isEmpty, row.t0 >= 0, row.t1 >= row.t0 else { return nil }
          if options.text.speakers, !row.speaker.isEmpty, row.speaker != "-1", labels[row.speaker] == nil {
            labels[row.speaker] = "说话人 \(labels.count + 1)"
          }
          return TranscriptSegment(t0: row.t0, t1: row.t1, text: text, isFinal: true,
                                   source: .others, speaker: labels[row.speaker])
        }
        await progress(.saving)
        return result
      }
    }
    throw Failure.timeout
  }
}
