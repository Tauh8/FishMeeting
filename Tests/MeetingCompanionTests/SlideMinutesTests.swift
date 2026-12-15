import CoreGraphics
import Foundation
import ImageIO
import Synchronization
import Testing
@testable import FishMeetingCore

func slideFixture(_ number: Int) throws -> CGImage {
  let canvas = try #require(CGContext(data: nil, width: 64, height: 36, bitsPerComponent: 8, bytesPerRow: 0,
    space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
  let level = CGFloat(number % 10) / 10
  canvas.setFillColor(red: level, green: level, blue: level, alpha: 1)
  canvas.fill(CGRect(x: 0, y: 0, width: 64, height: 36))
  return try #require(canvas.makeImage())
}

private func slides(_ count: Int) throws -> URL {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
  for n in (1...count).reversed() {
    try MeetingSlides.save(slideFixture(n), at: Double(n), in: root)
  }
  return root
}

private let original = LLMRequest(systemPrompt: "纪要格式", userPrompt: "发言与手记", expectsJSON: true)
private func job(_ call: @escaping SlideMinutes.Call) -> SlideMinutes {
  SlideMinutes(request: original, language: .chinese, progress: { _ in }, call: call)
}

@Test func slidesOnlyUseEligibleJPEGsAndFillRowsTopToBottom() throws {
  let root = try slides(9)
  let fm = FileManager.default
  defer { try? fm.removeItem(at: root) }
  let folder = MeetingSlides.directory(root)
  let files = try fm.contentsOfDirectory(atPath: folder.path)
  #expect(files.count == 9 && files.allSatisfy { $0.hasSuffix(".jpg") })
  try "旧版识别文字".write(to: folder.appendingPathComponent("000001000.txt"), atomically: true, encoding: .utf8)
  let first = folder.appendingPathComponent("000001000.jpg")
  try fm.createSymbolicLink(at: folder.appendingPathComponent("000011000.jpg"), withDestinationURL: first)
  try fm.copyItem(at: first, to: folder.appendingPathComponent("private.jpg"))
  let excluded = [ExcludedRange(start: 1, end: 3, origin: "test"), ExcludedRange(start: 6, origin: "test")]
  #expect(MeetingSlides.pages(root, excluded: excluded).map(\.ms) == [4000, 5000])
  #expect(!MeetingSlides.hasPages(root, excluded: [.init(start: 0, origin: "test")]))
  let pages = MeetingSlides.pages(root, excluded: [])
  #expect(pages.map(\.ms) == (1...9).map { $0 * 1000 })
  let sheet = try MeetingSlides.sheet(pages)
  let source = try #require(CGImageSourceCreateWithData(sheet.jpeg as CFData, nil))
  let image = try #require(CGImageSourceCreateImageAtIndex(source, 0, nil))
  #expect(image.width == 204 && image.height == 120 && sheet.columns == 3)
  let canvas = try #require(CGContext(data: nil, width: image.width, height: image.height,
    bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
    bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue | CGBitmapInfo.byteOrder32Big.rawValue))
  canvas.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
  let pixels = try #require(canvas.data).assumingMemoryBound(to: UInt8.self)
  for i in 0..<9 {
    let offset = (18 + i / 3 * 42) * canvas.bytesPerRow + (32 + i % 3 * 70) * 4
    #expect(abs(Int(pixels[offset]) - (i + 1) * 255 / 10) < 5)
  }
  try Data([0, 1]).write(to: first)
  #expect(throws: SlideRequestError.unreadable) { try MeetingSlides.sheet(pages) }
}

@Test func nineteenScreenshotsGoInOneMinutesRequest() async throws {
  let root = try slides(19)
  defer { try? FileManager.default.removeItem(at: root) }
  let pages = MeetingSlides.pages(root, excluded: [])
  let expected = try [Array(pages[0..<9]), Array(pages[9..<18]), [pages[18]]].map { try MeetingSlides.sheet($0).jpeg }
  let calls = Mutex(0)
  let model = job { input, final in
    calls.withLock { $0 += 1 }
    #expect(final && input.expectsJSON)
    #expect(input.jpegImages == expected)
    #expect(input.userPrompt.contains(original.userPrompt))
    #expect(input.userPrompt.contains("00:00:09\n图2 · 3 列，依次为 00:00:10"))
    #expect(input.userPrompt.hasSuffix("图3 · 1 列，依次为 00:00:19"))
    return LLMResponse(text: "成稿")
  }
  let output = try await model.generate(pages: pages)
  #expect(output.text == "成稿")
  #expect(calls.withLock { $0 } == 1)
}

@Test func onlyRejectedBatchesAreSplitAndAcceptedPagesAreMergedOnce() async throws {
  let root = try slides(19)
  defer { try? FileManager.default.removeItem(at: root) }
  let history = Mutex<[Int]>([])
  let model = job { input, final in
    let count = input.jpegImages.count
    history.withLock { $0.append(count) }
    if count > 1 {
      throw HTTPTransportError.unsuccessfulStatus(code: 413, body: "")
    }
    if count == 1 {
      #expect(!final && !input.expectsJSON && !input.userPrompt.contains(original.userPrompt))
      let lastTime = String(input.userPrompt.suffix(8))
      return LLMResponse(text: "画面截至 " + lastTime)
    }
    #expect(final && input.expectsJSON && input.userPrompt.contains(original.userPrompt))
    #expect(input.userPrompt.components(separatedBy: "\n").filter { $0.hasPrefix("画面截至") }
      == ["画面截至 00:00:09", "画面截至 00:00:18", "画面截至 00:00:19"])
    return LLMResponse(text: "合并成稿")
  }
  let output = try await model.generate(pages: MeetingSlides.pages(root, excluded: []))
  #expect(output.text == "合并成稿")
  #expect(history.withLock { $0 } == [3, 1, 2, 1, 1, 0])
}

@Test func oneOversizeCompositeIsRegroupedAndSinglePageRetriesAreBounded() async throws {
  let root = try slides(9)
  defer { try? FileManager.default.removeItem(at: root) }
  let pages = MeetingSlides.pages(root, excluded: [])
  let calls = Mutex<[Int]>([])
  let model = job { input, final in
    let count = input.jpegImages.isEmpty ? 0 : input.userPrompt.components(separatedBy: "00:00:").count - 1
    calls.withLock { $0.append(count) }
    if count > 5 { return LLMResponse(text: "超出单次文件限制，请分批上传。") }
    return LLMResponse(text: "完成")
  }
  _ = try await model.generate(pages: pages)
  #expect(calls.withLock { $0 } == [9, 4, 5, 0])
  let tries = Mutex(0)
  let tooLarge = job { _, _ in
    tries.withLock { $0 += 1 }
    throw HTTPTransportError.unsuccessfulStatus(code: 400, body: "image_too_large")
  }
  await #expect(throws: SlideRequestError.limit) { try await tooLarge.generate(pages: [pages[0]]) }
  #expect(tries.withLock { $0 } == 2)
}

@Test func memoryBudgetPagesWithoutSendingAnyOversizedAttempt() async throws {
  let root = try slides(10)
  defer { try? FileManager.default.removeItem(at: root) }
  let history = Mutex<[Int]>([])
  let model = job { input, final in
    history.withLock { $0.append(input.jpegImages.count) }
    #expect(final == input.jpegImages.isEmpty)
    return LLMResponse(text: "完成")
  }
  _ = try await model.generate(pages: MeetingSlides.pages(root, excluded: []), byteBudget: 1)
  #expect(history.withLock { $0 } == [1, 1, 0])
}

@Test func modelRejectionDoesNotSilentlyDropImagesOrRetryUnrelatedErrors() async throws {
  #expect(SlideRequestError.classify(LLMClientError.streamFailed("单次上传的文件大小超过限制")) == .limit)
  #expect(SlideRequestError.refusal("讨论超出单次文件限制的解决方案") == nil)
  #expect(SlideRequestError.refusal(#"{"text":"too many images"}"#) == nil)
  #expect(SlideRequestError.classify(status: 422, body: "At most 2 images per request") == .limit)
  #expect(SlideRequestError.classify(status: 400, body: "图片数量超出上限") == .limit)
  #expect(SlideRequestError.classify(status: 401, body: "image too large") == nil)
  #expect(SlideRequestError.classify(status: 429, body: "too many files") == nil)
  #expect(SlideRequestError.classify(status: 400, body: "image rate limit exceeded") == nil)
  let root = try slides(10)
  defer { try? FileManager.default.removeItem(at: root) }
  let pages = MeetingSlides.pages(root, excluded: [])
  let calls = Mutex(0)
  let model = job { _, _ in
    calls.withLock { $0 += 1 }
    throw HTTPTransportError.unsuccessfulStatus(code: 400, body: "This model does not support images")
  }
  await #expect(throws: SlideRequestError.unsupported) { try await model.generate(pages: pages) }
  #expect(calls.withLock { $0 } == 1)
  let task = Task {
    withUnsafeCurrentTask { $0?.cancel() }
    return try await model.generate(pages: pages)
  }
  await #expect(throws: CancellationError.self) { try await task.value }
  #expect(calls.withLock { $0 } == 1)
}

@Test func responsesAndMessagesUseTheirNativeImageFormats() throws {
  let request = LLMRequest(systemPrompt: "系统", userPrompt: "转写", jpegImages: [Data([1, 2]), Data([3, 4])])
  let http = try OpenAIResponses.makeRequest(request, endpoint: URL(string: "https://example.com/v1/responses")!,
    model: "fixture", bearer: "fake", reasoningEffort: nil, idleTimeout: 10)
  let body = try #require(try JSONSerialization.jsonObject(with: http.httpBody!) as? [String: Any])
  let input = try #require(body["input"] as? [[String: Any]])
  let content = try #require(input.first?["content"] as? [[String: String]])
  #expect(content.compactMap { $0["type"] } == ["input_text", "input_image", "input_image"])
  #expect(content.last?["image_url"] == "data:image/jpeg;base64,AwQ=")
  let anthropic = AnthropicMessagesContract.requestBody(model: "fixture", request: request, level: .low)
  let messages = try #require(anthropic["messages"] as? [[String: Any]])
  let parts = try #require(messages.first?["content"] as? [[String: Any]])
  #expect(parts.compactMap { $0["type"] as? String } == ["image", "image", "text"])
  let source = try #require(parts.first?["source"] as? [String: String])
  #expect(source == ["type": "base64", "media_type": "image/jpeg", "data": "AQI="])
}

private final class CappedImageTransport: HTTPTransport, Sendable {
  let calls = Mutex<[Int]>([])
  func data(for request: URLRequest) async throws -> (Data, HTTPURLResponse) { throw CancellationError() }
  func upload(for request: URLRequest, fromFile: URL) async throws -> (Data, HTTPURLResponse) { throw CancellationError() }

  func lines(for request: URLRequest) async throws -> (AsyncThrowingStream<String, Error>, HTTPURLResponse) {
    let body = try #require(try JSONSerialization.jsonObject(with: request.httpBody!) as? [String: Any])
    let messages = try #require(body["messages"] as? [[String: Any]])
    let parts = messages.last?["content"] as? [[String: Any]]
    let imageCount = parts?.filter { $0["type"] as? String == "image_url" }.count ?? 0
    let turn = calls.withLock { $0.append(imageCount); return $0.count }
    let status = turn == 1 ? 422 : 200
    let http = try #require(HTTPURLResponse(url: request.url!, statusCode: status, httpVersion: nil,
                                          headerFields: ["Content-Type": "text/event-stream"]))
    let event: String
    if turn == 1 {
      event = #"{"error":{"message":"At most 2 images per request"}}"#
    } else if imageCount > 1 {
      event = #"data: {"error":{"code":"too_many_images"}}"#
    } else {
      let text = imageCount == 1 ? "画面小结" : "最终稿"
      if imageCount == 0 {
        let prompt = try #require(messages.last?["content"] as? String)
        #expect(prompt.components(separatedBy: "画面小结").count == 4)
      }
      event = #"data: {"choices":[{"delta":{"content":"\#(text)"},"index":0,"finish_reason":"stop"}]}"#
    }
    return (AsyncThrowingStream { continuation in
      for line in [event, "", "data: [DONE]", ""] { continuation.yield(line) }
      continuation.finish()
    }, http)
  }
}

@Test func HTTPAndStreamLimitRejectionsUseTheSameImageFallback() async throws {
  let root = try slides(19)
  defer { try? FileManager.default.removeItem(at: root) }
  let transport = CappedImageTransport()
  let client = OpenAICompatibleLLMClient(
    configuration: .init(baseURL: URL(string: "https://provider.example.com/v1")!, apiKey: "fake", model: "fixture"),
    transport: transport, diagnosticsLedger: .init(disabled: true))
  let model = job { input, _ in try await client.complete(input) }
  let result = try await model.generate(pages: MeetingSlides.pages(root, excluded: []))
  #expect(result.text == "最终稿")
  #expect(transport.calls.withLock { $0 } == [3, 1, 2, 1, 1, 0])
  let advice = LLMRecoveryAdvice.project(SlideRequestError.unsupported,
    context: .init(feature: .minutes, role: .minutesLLM))
  #expect(advice?.action == .editModel)
}
