import Foundation

/// 只持久化已知的错误类别，避免保留原始响应、密钥、模型路径或会议文字。
public enum LiveTranscriptionIssue: String, Sendable {
  case missingKey, keyAccess, missingModel, configuration, rejected
  case draftFallback, emptyResult, requestRejected
  case backlog, conversion, connection, finalPhrase, invalidResponse, startup, save

  static func atStartup(_ error: Error) -> Self {
    switch error {
    case DoubaoRealtimeProtocol.Failure.missingKey,
         ProviderRuntimeConfigurationError.missingSecret, ProviderChannelError.missingChannelSecret:
      return .missingKey
    case is KeychainError: return .keyAccess
    case TranscriberEngineError.missingLocalModel, ProviderRuntimeConfigurationError.missingModel:
      return .missingModel
    case TranscriberEngineError.unsupportedProvider, is ProviderRuntimeConfigurationError,
         is ProviderChannelError:
      return .configuration
    case is URLError, DoubaoRealtimeProtocol.Failure.interrupted: return .connection
    case DoubaoRealtimeProtocol.Failure.rejected: return .rejected
    case DoubaoRealtimeProtocol.Failure.invalidMessage: return .invalidResponse
    case CocoaError.fileWriteNoPermission, CocoaError.fileWriteOutOfSpace, CocoaError.fileWriteUnknown:
      return .save
    default: return .startup
    }
  }

  public var message: String {
    switch self {
    case .missingKey: return "未配置豆包语音 API Key"
    case .keyAccess: return "无法读取语音密钥，请在模型与服务中检查"
    case .missingModel: return "未找到本机转写模型，请下载模型或切换转写引擎"
    case .configuration: return "实时转写引擎配置不完整"
    case .rejected: return "豆包拒绝了转写请求，请检查密钥、服务权限和并发额度"
    case .requestRejected: return "服务拒绝了单次请求，转写仍在继续，请检查对应时段"
    case .draftFallback: return "部分语句未返回定稿，已保留临时字幕，请对照录音核实"
    case .emptyResult: return "部分语音未返回文字，请对照录音核实"
    case .conversion: return "音频格式转换失败，部分内容可能缺失"
    case .backlog: return "语音发送积压，部分音频未能实时转写"
    case .connection: return "实时转写连接中断，部分内容可能缺失"
    case .finalPhrase: return "转写连接在结束时断开，末句可能不完整"
    case .invalidResponse: return "豆包返回的数据无法解析"
    case .startup: return "实时转写未能启动"
    case .save: return "实时转写未能写入本机，请检查磁盘空间和写入权限"
    }
  }
}

/// 保存同一路、同类事件的首末时间和次数。旧版记录可能没有原因或来源。
public struct InMeetingFailureRecord: Codable, Equatable, Sendable {
  public enum Kind: String, Codable, Sendable {
    /// 会中总结(快路或慢路)一次请求、解析或写盘失败。
    case liveSummary
    /// 会中速记启动失败或保存失败。
    case liveTranscriber
    /// 麦克风连续 30 秒纯静音。
    case microphoneSilent
    /// 按 App 录系统声音失败,改录全部系统声音也没恢复。
    case systemAudio
  }

  public let kind: Kind
  /// 根据 kind 解读为实时转写或会中总结的原因码，不直接展示未知值。
  public let cause: String?
  public var count: Int
  public let source: AudioSource?
  public let lane: SummaryLane?
  public private(set) var firstAt: Date
  public var lastAt: Date

  public init(
    kind: Kind, cause: String?, count: Int = 1, firstAt: Date, lastAt: Date? = nil,
    source: AudioSource? = nil, lane: SummaryLane? = nil
  ) {
    self.source = source
    self.lane = lane
    self.kind = kind
    self.cause = cause
    self.count = count
    self.firstAt = firstAt
    self.lastAt = lastAt ?? firstAt
  }

  public var title: String {
    switch kind {
    case .liveSummary:
      switch lane {
      case .fast: return "即时摘要"
      case .slow: return "话题整理"
      case nil: return "实时纪要"
      }
    case .liveTranscriber:
      switch source {
      case .others: return "电脑声音转写"
      case .me: return "麦克风转写"
      case nil: return transcriptionIssue == nil ? "实时转写异常" : "实时转写"
      }
    case .microphoneSilent: return "麦克风连续 30 秒没有声音"
    case .systemAudio: return "系统声音可能没有录上"
    }
  }

  /// 会中总结结果没能写进本机(不是模型的问题)。
  public static let persistenceCause = "persistence"

  public var transcriptionIssue: LiveTranscriptionIssue? {
    kind == .liveTranscriber ? cause.flatMap(LiveTranscriptionIssue.init) : nil
  }

  public var summaryIssue: LLMRecoveryAdvice.Cause? {
    kind == .liveSummary ? cause.flatMap(LLMRecoveryAdvice.Cause.init) : nil
  }

  public var causeText: String? {
    if kind == .liveTranscriber {
      return transcriptionIssue?.message ?? "未记录具体原因"
    }
    guard kind == .liveSummary else { return nil }
    switch cause {
    case Self.persistenceCause: return "纪要未能写入本机"
    case "timeout": return "请求超时，本轮未更新"
    case "networkService": return "网络或模型服务暂时不可用"
    case "invalidResponse": return "无法解析模型返回的内容"
    default: break
    }
    guard let llmCause = summaryIssue else { return "未更新，未记录具体原因" }
    switch llmCause {
    case .missingKey: return "未配置模型服务商的 API Key"
    case .missingModel: return "未选择语言模型"
    case .configuration: return "服务商或模型配置不完整"
    case .connection: return "未能连接模型服务"
    case .history, .unknown: return "未更新，原因不明"
    default: break
    }
    return LLMRecoveryAdvice(
      cause: llmCause, context: LLMFailureContext(feature: .liveSummary, occurredAt: nil),
      httpStatus: nil, providerCode: nil, eventID: nil
    ).message
  }

  /// 把新的一批按「类别 + 原因」并进已有记录:次数相加,时间取首末。
  public static func merging(_ existing: [Self], with new: [Self]) -> [Self] {
    var merged = existing
    for record in new {
      if let index = merged.firstIndex(where: {
        $0.kind == record.kind && $0.cause == record.cause
          && $0.source == record.source && $0.lane == record.lane
      }) {
        merged[index].firstAt = min(merged[index].firstAt, record.firstAt)
        merged[index].count += record.count
        merged[index].lastAt = max(merged[index].lastAt, record.lastAt)
      } else {
        merged.append(record)
      }
    }
    return merged
  }
}

/// 一场会议进行中的累计。只在拥有者的隔离域里用(LiveSummaryFeed / RecordingSession 都在主线程)。
public struct InMeetingFailureLog: Equatable, Sendable {
  public private(set) var records: [InMeetingFailureRecord] = []

  public init() {}

  public mutating func note(
    _ kind: InMeetingFailureRecord.Kind, cause: String? = nil, at date: Date = Date(),
    source: AudioSource? = nil, lane: SummaryLane? = nil
  ) {
    let event = InMeetingFailureRecord(kind: kind, cause: cause, firstAt: date, source: source, lane: lane)
    records = InMeetingFailureRecord.merging(records, with: [event])
  }

  mutating func noteTranscription(_ issue: LiveTranscriptionIssue, source: AudioSource? = nil) {
    note(.liveTranscriber, cause: issue.rawValue, source: source)
  }

  /// 把另一份记录并进来(按「类别 + 原因」合并)。
  public mutating func absorb(_ other: InMeetingFailureLog) {
    records = InMeetingFailureRecord.merging(records, with: other.records)
  }

  public mutating func reset() { records = [] }
}
