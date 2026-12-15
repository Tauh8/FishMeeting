import Foundation
import Testing
@testable import FishMeetingCore
@testable import FishMeetingUI

private actor CatalogTransport: HTTPTransport {
  let pages: [String]
  let status: Int
  var requests = [URLRequest]()

  init(_ pages: [String], status: Int = 200) {
    self.pages = pages
    self.status = status
  }

  func data(for request: URLRequest) async throws -> (Data, HTTPURLResponse) {
    let url = try #require(request.url)
    let body = try #require(pages.dropFirst(requests.count).first)
    requests.append(request)
    #expect(request.httpMethod == "GET")
    #expect(request.httpBody == nil)
    #expect(!url.absoluteString.contains("test-credential"))
    let response = try #require(HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: nil))
    return (Data(body.utf8), response)
  }
  func upload(for request: URLRequest, fromFile: URL) async throws -> (Data, HTTPURLResponse) {
    throw CancellationError()
  }
  func lines(for request: URLRequest) async throws -> (AsyncThrowingStream<String, Error>, HTTPURLResponse) {
    throw CancellationError()
  }
}

private func catalogClient(_ id: String, _ mock: CatalogTransport, address: String? = nil) throws -> any LLMClient {
  let descriptor = try #require(ProviderRegistry().provider(id: id, for: .minutesLLM))
  let url = try #require(URL(string: address ?? descriptor.defaultBaseURL))
  let config = LLMClientConfiguration(providerID: id, baseURL: url, apiKey: "test-credential", model: "unused")
  if id == AnthropicMessagesContract.providerID {
    return AnthropicMessagesLLMClient(configuration: config, transport: mock)
  }
  return OpenAICompatibleLLMClient(configuration: config, transport: mock)
}

@Test(arguments: ["deepseek", "qwen", "glm", "volcengine-ark", "openai", "kimi", "siliconflow", "openrouter", "xai"])
func compatibleProviderCatalogs(provider: String) async throws {
  let transport = CatalogTransport([#"""
    {"data":[{"id":"chat-1"},{"id":"chat-1"},{"id":"chat-2","domain":"VLM"},
             {"id":"text-embedding-3"},{"id":"speech","domain":"Audio"},
             {"id":"image","architecture":{"output_modalities":["image"]}},
             {"id":"expired","status":"Shutdown"},{"id":" "},{"id":"test-credential"}]}
    """#])
  let client = try catalogClient(provider, transport)
  let ids = try await client.fetchModelCatalog()
  #expect(ids == ["chat-1", "chat-2"])
  let requests = await transport.requests
  let request = try #require(requests.first)
  let base = try #require(ProviderRegistry().provider(id: provider, for: .minutesLLM)?.defaultBaseURL)
  let suffix = provider == "openrouter" ? "/models/user" : (provider == "siliconflow" ? "/models?sub_type=chat" : "/models")
  #expect(request.url?.absoluteString == base + suffix)
  #expect(request.value(forHTTPHeaderField: "Authorization") == "Bearer test-credential")
}

@Test func geminiNativeListFollowsOpaqueTokens() async throws {
  let transport = CatalogTransport([
    #"{"models":[{"name":"models/gemini-pro","supportedGenerationMethods":["generateContent"]},{"name":"models/vector","supportedGenerationMethods":["embedContent"]}],"nextPageToken":"a/b=2"}"#,
    #"{"models":[{"name":"models/gemini-pro"},{"name":"models/gemini-flash"}]}"#
  ])
  let client = try catalogClient("gemini", transport)
  let models = try await client.fetchModelCatalog()
  #expect(models == ["gemini-pro", "gemini-flash"])
  let requests = await transport.requests
  #expect(requests.count == 2)
  for request in requests {
    #expect(request.url?.path == "/v1beta/models")
    #expect(request.value(forHTTPHeaderField: "x-goog-api-key") == "test-credential")
    #expect(request.value(forHTTPHeaderField: "Authorization") == nil)
  }
  let url = try #require(requests.last?.url)
  let query = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems
  #expect(query?.contains(URLQueryItem(name: "pageToken", value: "a/b=2")) == true)
}

@Test func claudePreservesNativeAuthAndPagination() async throws {
  let transport = CatalogTransport([
    #"{"data":[{"id":"opus"}],"has_more":true,"last_id":"opus"}"#,
    #"{"data":[{"id":"sonnet"}],"has_more":false}"#
  ])
  let client = try catalogClient("anthropic", transport, address: "https://api.anthropic.com/v1/messages")
  #expect(try await client.fetchModelCatalog() == ["opus", "sonnet"])
  let requests = await transport.requests
  let next = try #require(requests.last)
  #expect(next.url?.path == "/v1/models")
  #expect(next.url?.query?.contains("after_id=opus") == true)
  #expect(next.value(forHTTPHeaderField: "x-api-key") == "test-credential")
  #expect(next.value(forHTTPHeaderField: "anthropic-version") == AnthropicMessagesContract.apiVersion)
}

@Test func bailianWorkspacePagination() async throws {
  let transport = CatalogTransport([
    #"{"output":{"models":[{"model":"text-model","capabilities":["TG"]}],"total":2}}"#,
    #"{"output":{"models":[{"model":"image-model","capabilities":["IG"]}],"total":2}}"#
  ])
  let client = try catalogClient("qwen", transport, address: "https://sample.cn-beijing.maas.aliyuncs.com/api/v1")
  #expect(try await client.fetchModelCatalog() == ["text-model"])
  let requests = await transport.requests
  #expect(requests.last?.url?.query?.contains("page_no=2") == true)
}

@Test(arguments: ["custom-openai-compatible", "gemini", "openrouter", "siliconflow"])
func proxyNeverSwitchesOriginsOrCredentials(provider: String) async throws {
  let transport = CatalogTransport([#"{"data":["company/chat"]}"#])
  let client = try catalogClient(provider, transport, address: "http://127.0.0.1:8888/v1/chat/completions")
  #expect(try await client.fetchModelCatalog() == ["company/chat"])
  let requests = await transport.requests
  #expect(requests.first?.url?.absoluteString == "http://127.0.0.1:8888/v1/models")
  #expect(requests.first?.value(forHTTPHeaderField: "Authorization") == "Bearer test-credential")
}

@Test func repeatedCursorsAndInsecureHostsFailClosed() async throws {
  let page = #"{"models":[{"name":"models/chat"}],"nextPageToken":"same"}"#
  let transport = CatalogTransport([page, page])
  let client = try catalogClient("gemini", transport)
  #expect(await client.availableModels() == nil)
  let other = try catalogClient("openai", transport, address: "http://remote.example/v1")
  #expect(await other.availableModels() == nil)
  #expect(await transport.requests.count == 2)
}

@Test @MainActor func catalogErrorsExcludeBodyAndExplainNextStep() async throws {
  let transport = CatalogTransport(["sensitive server message"], status: 401)
  let client = try catalogClient("deepseek", transport)
  do {
    _ = try await client.fetchModelCatalog()
    Issue.record("Expected authentication error")
  } catch {
    let message = ChannelEditorView.catalogFailure(error)
    #expect(message.contains("API Key"))
    #expect(!message.contains("sensitive"))
  }
}

@Test func draftFiltersPreserveSelectedAndManualModels() throws {
  let preset = try #require(ProviderRegistry().provider(id: "deepseek", for: .minutesLLM))
  var d = ProviderEditorDraft(preset: preset)
  d.catalog = ["A", "A", "B", "Long-Context"]
  d.toggle("A")
  d.query = "long"
  #expect(d.found == ["Long-Context"])
  #expect(d.selected == ["A"])
  d.query = " private-ID "
  d.addInput()
  #expect(d.found == ["A", "private-ID"])
  d.toggle("A")
  d.onlySelected = false
  #expect(d.found == ["A", "B", "Long-Context", "private-ID"])
  d.catalog = ["Z"]
  #expect(d.selected == ["private-ID"])
  #expect(d.channel.canReuseKey(for: "https://api.deepseek.com:443/v2", provider: "deepseek"))
  #expect(!d.channel.canReuseKey(for: "https://api.deepseek.com:8888/v1", provider: "deepseek"))
  #expect(!d.channel.canReuseKey(for: "https://api.deepseek.com.other.test/v1", provider: "deepseek"))
  #expect(!d.channel.canReuseKey(for: "https://api.deepseek.com/v1", provider: "custom-openai-compatible"))
}

@Test func returnDoesNotTurnPartialSearchIntoAModelID() throws {
  let preset = try #require(ProviderRegistry().provider(id: "deepseek", for: .minutesLLM))
  var draft = ProviderEditorDraft(preset: preset)
  draft.catalog = ["example-flash", "example-fast"]
  draft.query = "exam"
  draft.submitSearch()
  #expect(draft.selected.isEmpty)
  draft.query = "flash"
  draft.submitSearch()
  #expect(draft.selected == ["example-flash"])
  draft.query = "private-full-id"
  draft.submitSearch()
  #expect(draft.selected == ["example-flash", "private-full-id"])
  #expect(draft.selectedTestModel == "private-full-id")
}

@Test @MainActor func savedKeyCanListModelsOnlyAtItsOwnOrigin() async throws {
  let suite = "test-provider-catalog-" + UUID().uuidString
  let defaults = try #require(UserDefaults(suiteName: suite))
  defer { defaults.removePersistentDomain(forName: suite) }
  let secrets = MemorySecrets()
  let settings = ProviderSettingsStore(defaults: defaults, secretStore: secrets)
  let saved = try settings.createChannel(
    name: "Catalog fixture", providerID: "deepseek", baseURL: "https://api.deepseek.com/v1",
    supportedRoles: [.minutesLLM], availableModels: ["chosen"], apiKey: "fixture")
  let restored = ProviderSettingsStore(defaults: defaults, secretStore: secrets)
  let channel = try #require(restored.configuration.channel(id: saved.id))
  #expect(channel.availableModels == ["chosen"])
  let transport = CatalogTransport([#"{"data":[{"id":"chosen"},{"id":"other"}]}"#])
  let client = try restored.makeLLMClient(forChannel: channel, model: "chosen", transport: transport)
  #expect(try await client.fetchModelCatalog() == ["chosen", "other"])
  #expect(restored.configuration.channel(id: saved.id)?.availableModels == ["chosen"])
  let requests = await transport.requests
  #expect(requests.first?.value(forHTTPHeaderField: "Authorization") == "Bearer fixture")
  var changed = channel
  changed.baseURL = "https://proxy.example/v1"
  #expect(throws: ProviderChannelError.self) {
    _ = try restored.makeLLMClient(forChannel: changed, model: "chosen", transport: transport)
  }
}
