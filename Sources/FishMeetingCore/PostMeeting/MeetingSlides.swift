import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// Compare settled pages, not consecutive pixels. A slow scroll must accumulate,
/// while a moving pointer, timestamp or continuously playing video should not trigger.
package struct SlideChangeDetector: Sendable {
  private var saved: [UInt8]?
  private var previous: [UInt8]?
  private var lastTime = -Double.infinity
  package init() {}

  package static func fingerprint(_ image: CGImage) -> [UInt8] {
    let w = 160, h = 90
    var pixels = [UInt8](repeating: 0, count: w * h)
    pixels.withUnsafeMutableBytes { raw in
      guard let ctx = CGContext(data: raw.baseAddress, width: w, height: h, bitsPerComponent: 8,
        bytesPerRow: w, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue)
      else { return }
      ctx.interpolationQuality = .high
      let bounds = CGRect(x: 0, y: 0, width: image.width, height: image.height)
      let inset = bounds.insetBy(dx: bounds.width * 0.035, dy: bounds.height * 0.09)
      ctx.draw(image.cropping(to: inset) ?? image, in: CGRect(x: 0, y: 0, width: w, height: h))
    }
    return pixels
  }

  package mutating func shouldSave(_ frame: [UInt8], at time: Double, manual: Bool = false) -> Bool {
    guard !frame.isEmpty else { return false }
    func difference(_ other: [UInt8]) -> Double {
      guard other.count == frame.count else { return 1 }
      var changed = 0
      for i in frame.indices where abs(Int(frame[i]) - Int(other[i])) >= 18 { changed += 1 }
      return Double(changed) / Double(frame.count)
    }
    defer { previous = frame }
    if !manual {
      guard let previous, time - lastTime >= 2.5, difference(previous) < 0.025 else { return false }
      if let saved, difference(saved) < 0.065 { return false }
    }
    saved = frame
    lastTime = time
    return true
  }
}

package enum MeetingSlides {
  package static func directory(_ meeting: URL) -> URL {
    meeting.appendingPathComponent("slides", isDirectory: true)
  }

  package static func save(_ image: CGImage, at seconds: Double, in meeting: URL) throws {
    let fm = FileManager.default
    let folder = directory(meeting)
    guard fm.fileExists(atPath: meeting.path) else { throw CocoaError(.fileNoSuchFile) }
    if !fm.fileExists(atPath: folder.path) {
      try fm.createDirectory(at: folder, withIntermediateDirectories: false)
    }
    guard try folder.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink != true else {
      throw CocoaError(.fileWriteNoPermission)
    }
    let name = String(format: "%09d", Int(seconds * 1000))
    let base = folder.appendingPathComponent(name)
    try jpeg(image, quality: 0.86).write(to: base.appendingPathExtension("jpg"), options: .atomic)
  }

  private static func jpeg(_ image: CGImage, quality: Double) throws -> Data {
    let data = NSMutableData()
    guard let output = CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil)
    else { throw CocoaError(.fileWriteUnknown) }
    CGImageDestinationAddImage(output, image, [kCGImageDestinationLossyCompressionQuality: quality] as CFDictionary)
    guard CGImageDestinationFinalize(output) else { throw CocoaError(.fileWriteUnknown) }
    return data as Data
  }

  struct Page: Sendable {
    let url: URL
    let ms: Int
    var time: String { TranscriptPublisher.elapsedLabel(Double(ms) / 1000) }
  }

  /// Only the app's timestamped JPEGs are eligible. Legacy text sidecars are never read.
  package static func hasPages(_ meeting: URL, excluded: [ExcludedRange]) -> Bool {
    !pages(meeting, excluded: excluded, firstOnly: true).isEmpty
  }

  static func pages(_ meeting: URL, excluded: [ExcludedRange], firstOnly: Bool = false) -> [Page] {
    let folder = directory(meeting)
    guard let info = try? folder.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey]),
      info.isDirectory == true, info.isSymbolicLink == false,
      let files = FileManager.default.enumerator(at: folder,
        includingPropertiesForKeys: [.isRegularFileKey, .isSymbolicLinkKey],
        options: [.skipsHiddenFiles, .skipsSubdirectoryDescendants])
    else { return [] }
    guard let edits = try? InsightEdits.read(meeting) else { return [] }
    let policy = ExclusionPolicy(excludedRanges: excluded)
    var result: [Page] = []
    for case let url as URL in files {
      let name = url.deletingPathExtension().lastPathComponent
      guard url.pathExtension == "jpg", name.utf8.allSatisfy({ (48...57).contains($0) }),
        let ms = Int(name), (0..<864000000).contains(ms),
        !edits.hidden.contains(ms), !policy.isExcluded(time: Double(ms) / 1000),
        let info = try? url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey]),
        info.isRegularFile == true, info.isSymbolicLink == false else { continue }
      result.append(Page(url: url, ms: ms))
      if firstOnly { break }
    }
    return result.sorted { $0.ms < $1.ms }
  }

  struct Sheet: Sendable {
    let pages: [Page]
    let columns: Int
    let jpeg: Data
    let reduced: Bool

    var index: String { "\(columns) 列，依次为 " + pages.map(\.time).joined(separator: "、") }
  }

  /// Decode thumbnails, never full-size window buffers for an entire meeting.
  /// Core Graphics starts at the lower left, whereas the index starts at the upper left.
  static func sheet(_ pages: [Page], reduced: Bool = false) throws -> Sheet {
    guard (1...9).contains(pages.count) else { throw SlideRequestError.unreadable }
    return try autoreleasepool {
      let limit = reduced ? 768 : (pages.count == 1 ? 1600 : 1024)
      let images: [CGImage] = try pages.map { page in
        try Task.checkCancellation()
        let file = URL(fileURLWithPath: page.url.path)
        guard let dir = try? file.deletingLastPathComponent().resourceValues(forKeys: [.isSymbolicLinkKey]),
          dir.isSymbolicLink == false,
          let info = try? file.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey]),
          info.isRegularFile == true, info.isSymbolicLink == false, (info.fileSize ?? 0) <= 32 * 1024 * 1024,
          let src = CGImageSourceCreateWithURL(file as CFURL, nil),
          CGImageSourceGetType(src) as String? == UTType.jpeg.identifier,
          let image = CGImageSourceCreateThumbnailAtIndex(src, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: limit,
          ] as CFDictionary) else { throw SlideRequestError.unreadable }
        return image
      }
      let cols = images.count == 1 ? 1 : (images.count <= 4 ? 2 : 3)
      let rows = (images.count + cols - 1) / cols
      let w = images.map(\.width).max()!, h = images.map(\.height).max()!
      let gap = 6
      let width = cols * w + (cols - 1) * gap
      let height = rows * h + (rows - 1) * gap
      guard let canvas = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8,
        bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
      else { throw SlideRequestError.unreadable }
      canvas.setFillColor(gray: 0.92, alpha: 1)
      canvas.fill(CGRect(x: 0, y: 0, width: width, height: height))
      for (i, image) in images.enumerated() {
        let x = i % cols * (w + gap) + (w - image.width) / 2
        let y = (rows - 1 - i / cols) * (h + gap) + (h - image.height) / 2
        canvas.draw(image, in: CGRect(x: x, y: y, width: image.width, height: image.height))
      }
      guard let output = canvas.makeImage(), let data = try? jpeg(output, quality: reduced ? 0.68 : 0.9)
      else { throw SlideRequestError.unreadable }
      return Sheet(pages: pages, columns: cols, jpeg: data, reduced: reduced)
    }
  }
}
