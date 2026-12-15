import Foundation

/// Model discovery uses the channel's own origin. A proxy must never silently
/// send its credential to the public API of the corresponding preset.
enum ProviderModelCatalog {
  struct Result {
    let models: [String]
    let byteCount: Int
  }

  private enum Format {
    case compatible, claude, gemini, openRouter, siliconFlow, bailian

    init(provider: String, root: URL) {
      let host = root.host?.lowercased() ?? ""
      let path = root.path.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
      switch provider {
      case AnthropicMessagesContract.providerID: self = .claude
      case "gemini" where host == "generativelanguage.googleapis.com" && path == "v1beta/openai":
        self = .gemini
      case "openrouter" where host == "openrouter.ai" && path == "api/v1":
        self = .openRouter
      case "siliconflow" where ["api.siliconflow.cn", "api.siliconflow.com"].contains(host):
        self = .siliconFlow
      case "qwen" where host.hasSuffix(".maas.aliyuncs.com") && path == "api/v1":
        self = .bailian
      default: self = .compatible
      }
    }
  }

  static func fetch(
    _ config: LLMClientConfiguration, transport: any HTTPTransport, timeout: TimeInterval
  ) async throws -> Result {
    var root = config.baseURL
    guard LLMEndpointPolicy(providerID: config.providerID).allows(root),
          root.user == nil, root.password == nil, root.fragment == nil else {
      throw LLMClientError.insecureEndpoint
    }
    if root.pathComponents.suffix(2) == ["chat", "completions"] {
      root.deleteLastPathComponent()
      root.deleteLastPathComponent()
    } else if ["models", "responses"].contains(root.lastPathComponent) {
      root.deleteLastPathComponent()
    }
    let format = Format(provider: config.providerID, root: root)
    var endpoint = root.appendingPathComponent("models")
    switch format {
    case .claude: endpoint = AnthropicMessagesContract.modelsURL(from: root)
    case .gemini: endpoint = root.deletingLastPathComponent().appendingPathComponent("models")
    case .openRouter: endpoint.appendPathComponent("user")
    default: break
    }

    var ids = [String](), seen = Set<String>(), cursors = Set<String>()
    var cursor: String?
    var bytes = 0, received = 0
    let limit = format == .claude ? AnthropicMessagesContract.maxModelPages : 32
    for page in 1...limit {
      try Task.checkCancellation()
      var items = [URLQueryItem]()
      switch format {
      case .claude:
        items.append(.init(name: "limit", value: String(AnthropicMessagesContract.modelPageLimit)))
        if let cursor { items.append(.init(name: "after_id", value: cursor)) }
      case .gemini:
        items.append(.init(name: "pageSize", value: "1000"))
        if let cursor { items.append(.init(name: "pageToken", value: cursor)) }
      case .siliconFlow:
        items.append(.init(name: "sub_type", value: "chat"))
      case .bailian:
        items.append(.init(name: "page_no", value: String(page)))
        items.append(.init(name: "page_size", value: "100"))
      default: break
      }
      let url = items.isEmpty ? endpoint : endpoint.appending(queryItems: items)
      guard SameOriginRedirect.allows(url, within: config.baseURL) else { throw LLMClientError.invalidEndpoint }
      var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalAndRemoteCacheData,
                               timeoutInterval: timeout)
      request.httpMethod = "GET"
      request.setValue("application/json", forHTTPHeaderField: "Accept")
      switch format {
      case .claude: AnthropicMessagesContract.applyHeaders(to: &request, apiKey: config.apiKey)
      case .gemini: request.setValue(config.apiKey, forHTTPHeaderField: "x-goog-api-key")
      default: request.setValue("Bearer \(config.apiKey)", forHTTPHeaderField: "Authorization")
      }
      let (data, response) = try await transport.data(for: request)
      try Task.checkCancellation()
      guard (200..<300).contains(response.statusCode) else {
        throw HTTPTransportError.unsuccessfulStatus(code: response.statusCode, body: "")
      }
      bytes += data.count
      guard bytes <= 24 * 1024 * 1024,
            let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
        throw LLMClientError.malformedResponse
      }
      let output = json["output"] as? [String: Any]
      guard let entries = (json["data"] ?? json["models"] ?? output?["models"]) as? [Any] else {
        throw LLMClientError.malformedResponse
      }
      received += entries.count
      for entry in entries {
        guard let id = modelID(entry, format: format), id != config.apiKey,
              seen.insert(id).inserted else { continue }
        ids.append(id)
      }
      if format == .gemini, let next = json["nextPageToken"] as? String, !next.isEmpty {
        cursor = next
      } else if format == .claude, json["has_more"] as? Bool == true {
        cursor = json["last_id"] as? String
      } else if format == .bailian, let total = output?["total"] as? Int, received < total {
        cursor = String(page)
      } else {
        return Result(models: ids, byteCount: bytes)
      }
      guard let cursor, !cursor.isEmpty, !entries.isEmpty, cursors.insert(cursor).inserted else {
        throw LLMClientError.malformedResponse
      }
    }
    throw LLMClientError.malformedResponse
  }

  private static func modelID(_ entry: Any, format: Format) -> String? {
    let row = entry as? [String: Any] ?? [:]
    if let methods = row["supportedGenerationMethods"] as? [String],
       !methods.contains("generateContent") { return nil }
    let architecture = row["architecture"] as? [String: Any]
    if let outputs = (architecture?["output_modalities"] ?? row["output_modalities"]) as? [String],
       !outputs.isEmpty, !outputs.contains("text") { return nil }
    if let domain = row["domain"] as? String,
       ["ImageGeneration", "VideoGeneration", "3DGeneration", "Audio", "Embedding"].contains(domain) { return nil }
    if let status = row["status"] as? String, ["shutdown", "disabled"].contains(status.lowercased()) { return nil }
    if format == .bailian, let capabilities = row["capabilities"] as? [String],
       !capabilities.isEmpty, !capabilities.contains("TG") { return nil }
    let value = entry as? String ?? (row["id"] ?? row["model"] ?? row["name"]) as? String
    guard var id = value?.trimmingCharacters(in: .whitespacesAndNewlines) else { return nil }
    if format == .gemini && id.hasPrefix("models/") { id.removeFirst(7) }
    guard !id.isEmpty, id.utf8.count <= 512, id.rangeOfCharacter(from: .controlCharacters) == nil else { return nil }
    // Many compatible APIs supply no capability metadata. Skip known non-chat
    // families only. Unusual private deployment IDs remain manually addable.
    let name = id.lowercased().split(separator: "/").last.map(String.init) ?? ""
    let excluded = ["whisper-", "tts-", "dall-e-", "sora-", "gpt-image-", "imagen-", "veo-",
                    "text-embedding-", "omni-moderation-", "text-moderation-", "grok-imagine-"]
    if excluded.contains(where: name.hasPrefix) ||
       ["-embedding", "-rerank", "-transcribe", "-tts", "-realtime", "-image-generation",
        "-native-audio", "-preview-image", "-image-preview"].contains(where: name.contains) { return nil }
    return id
  }
}

extension ProviderChannel {
  public func canReuseKey(for url: String, provider: String) -> Bool {
    guard provider == providerID, let origin = URL(string: baseURL),
          let target = URL(string: url.trimmingCharacters(in: .whitespacesAndNewlines)),
          target.user == nil, target.password == nil else { return false }
    return SameOriginRedirect.allows(target, within: origin)
  }
}
