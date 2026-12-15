import Foundation

public enum LiveTranscriptReadError: LocalizedError, Sendable {
  case invalidRecord(line: Int)

  public var errorDescription: String? {
    switch self {
    case .invalidRecord(let line):
      return "实时速记文件第 \(line) 行无法解析"
    }
  }
}

public actor LiveTranscriptWriter {
  private struct Record: Codable {
    let t0: TimeInterval
    let t1: TimeInterval
    let source: AudioSource
    let speaker: String?
    let words: [TranscriptWord]?
    let text: String
  }

  private let fileURL: URL
  private let encoder: JSONEncoder
  private var finalSegments: [TranscriptSegment] = []

  public init(fileURL: URL) throws {
    self.fileURL = fileURL
    encoder = JSONEncoder()
    encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]

    try FileManager.default.createDirectory(
      at: fileURL.deletingLastPathComponent(),
      withIntermediateDirectories: true
    )
    try Data().write(to: fileURL, options: .atomic)
  }

  public func append(_ segment: TranscriptSegment) throws {
    guard segment.isFinal else {
      return
    }

    let alreadyStored = finalSegments.contains {
      $0.source == segment.source
        && $0.t0 == segment.t0
        && $0.t1 == segment.t1
        && $0.text == segment.text
    }
    guard !alreadyStored else {
      return
    }

    finalSegments.append(segment)
    let handle = try FileHandle(forWritingTo: fileURL)
    defer { try? handle.close() }
    try handle.seekToEnd()
    try handle.write(contentsOf: encodedLine(segment))
  }

  // A complete, already deduplicated file import needs just one atomic write.
  func writeImported(_ segments: [TranscriptSegment]) throws {
    finalSegments = segments
    try finish()
  }

  public func finish() throws {
    finalSegments.sort(by: Self.areInTimelineOrder)
    try writeAllSegments()
  }

  public static func read(from fileURL: URL) throws -> [TranscriptSegment] {
    let data = try Data(contentsOf: fileURL)
    let decoder = JSONDecoder()
    return try data.split(separator: 0x0A).enumerated().map { index, line in
      let record: Record
      do {
        record = try decoder.decode(Record.self, from: Data(line))
      } catch {
        throw LiveTranscriptReadError.invalidRecord(line: index + 1)
      }
      return TranscriptSegment(
        t0: record.t0,
        t1: record.t1,
        text: record.text,
        isFinal: true,
        source: record.source, speaker: record.speaker, words: record.words
      )
    }
  }

  private func writeAllSegments() throws {
    var data = Data()
    for segment in finalSegments {
      data.append(try encodedLine(segment))
    }
    try data.write(to: fileURL, options: .atomic)
  }

  private func encodedLine(_ segment: TranscriptSegment) throws -> Data {
      let record = Record(
        t0: segment.t0,
        t1: segment.t1,
        source: segment.source, speaker: segment.speaker, words: segment.words,
        text: segment.text
      )
    var data = try encoder.encode(record)
    data.append(0x0A)
    return data
  }

  private static func areInTimelineOrder(
    _ lhs: TranscriptSegment,
    _ rhs: TranscriptSegment
  ) -> Bool {
    if lhs.t0 != rhs.t0 {
      return lhs.t0 < rhs.t0
    }
    if lhs.t1 != rhs.t1 {
      return lhs.t1 < rhs.t1
    }
    return lhs.source.rawValue < rhs.source.rawValue
  }
}
