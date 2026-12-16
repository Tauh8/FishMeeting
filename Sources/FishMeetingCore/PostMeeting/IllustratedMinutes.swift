import Foundation

package enum IllustratedMinutes {
  static func escape(_ text: String) -> String {
    text.replacingOccurrences(of: "&", with: "&amp;").replacingOccurrences(of: "<", with: "&lt;")
      .replacingOccurrences(of: ">", with: "&gt;").replacingOccurrences(of: "\"", with: "&quot;")
      .replacingOccurrences(of: "'", with: "&#39;")
  }

  /// Stream to a sibling file. Keep memory bounded to a single validated, re-encoded page.
  package static func export(document: MeetingMinutesDocument, title: String, folder: URL, to destination: URL) throws {
    let context = InsightContext.load(folder)
    guard !context.failed else { throw CocoaError(.fileReadCorruptFile) }
    let tmp = destination.deletingLastPathComponent().appending(path: "." + UUID().uuidString)
    let fm = FileManager.default
    guard fm.createFile(atPath: tmp.path, contents: nil, attributes: [.posixPermissions: 0o600]) else {
      throw CocoaError(.fileWriteUnknown)
    }
    defer { try? fm.removeItem(at: tmp) }
    let file = try FileHandle(forWritingTo: tmp)
    defer { try? file.close() }
    func write(_ html: String) throws { try file.write(contentsOf: Data((html + "\n").utf8)) }
    func list(_ heading: String, _ items: [String]) throws {
      guard !items.isEmpty else { return }
      try write("<h2>\(heading)</h2><ul>")
      for item in items { try write("<li>\(escape(item))</li>") }
      try write("</ul>")
    }
    try write("""
      <!doctype html><html lang="zh-CN"><meta charset="utf-8">
      <meta http-equiv="Content-Security-Policy" content="default-src 'none';img-src data:;style-src 'unsafe-inline'">
      <meta name="viewport" content="width=device-width,initial-scale=1"><title>\(escape(title))</title>
      <style>body{margin:48px auto;padding:0 24px;max-width:790px;color:#152440;font:16px/1.75 system-ui;overflow-wrap:anywhere}
      h2{border-bottom:1px solid #dde5f3;padding-bottom:6px;margin-top:34px}small,time,figcaption{color:#53658a}
      span{color:#2254ae;background:#edf4ff;border-radius:14px;padding:4px 9px;font-size:13px}
      figure{margin:14px 0;break-inside:avoid}img{width:264px;max-width:100%;border-radius:12px}pre{white-space:pre-wrap}</style>
      <body><small>FishMeeting · 会议纪要</small><h1>\(escape(title))</h1>
      """)
    var shown = Set<String>()
    func figure(_ item: AnchoredText) throws {
      guard context.allows(InsightPoint(item)), let time = item.insight?.slide,
            let url = context.pages[time], shown.insert(time).inserted,
            let ms = Int(url.deletingPathExtension().lastPathComponent) else { return }
      let caption = escape(item.insight?.caption ?? "")
      let data = try MeetingSlides.sheet([.init(url: url, ms: ms)]).jpeg
      try write("<figure><img alt=\"\(caption)\" src=\"data:image/jpeg;base64,\(data.base64EncodedString())\">")
      try write("<figcaption>\(escape(time)) · \(caption)</figcaption></figure>")
    }
    if !document.coreConclusions.isEmpty {
      try write("<h2>会议结论</h2>")
      for item in document.coreConclusions {
        try Task.checkCancellation()
        try write("<p>\(escape(item.content.text))</p>")
        try figure(item.content)
      }
    }
    for block in document.skeleton?.blocks ?? [] {
      try write("<pre>" + escape(SummaryMarkdownRenderer.render(block).joined(separator: "\n")) + "</pre>")
    }
    var heading = ""
    for item in document.keyDiscussions {
      try Task.checkCancellation()
      let point = InsightPoint(item)
      guard context.allows(point) else { continue }
      let title = point.heading.isEmpty ? "关键讨论" : point.heading
      if heading != title { try write("<h2>\(escape(title))</h2>"); heading = title }
      let labels = context.tags(point).map { "<span>\(escape($0.name))</span>" }.joined(separator: " ")
      try write("<p><time>\(escape(item.anchor?.timecode ?? ""))</time> \(escape(item.text)) \(labels)</p>")
      try figure(item)
    }
    try list("决策依据", document.decisions.map { $0.issue + " · " + $0.rationale })
    try list("后续行动", document.actionItems.map { [$0.owner, $0.text, $0.deadline].compactMap { $0 }.joined(separator: " · ") })
    try list("仍需讨论", document.openQuestions.map(\.content.text))
    try write("</body></html>")
    try file.synchronize()
    guard rename(tmp.path, destination.path) == 0 else { throw CocoaError(.fileWriteUnknown) }
  }
}
