import AppKit

// Finder places the three real icons above this artwork. All coordinates here
// are top-left points, matching the layout in dmg-settings.py.
let width = 760, height = 516
let output = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let mark = NSImage(contentsOfFile: "Support/Brand/FishMeeting.png")!
let ink = NSColor(srgbRed: 0.075, green: 0.13, blue: 0.25, alpha: 1)
let secondary = NSColor(srgbRed: 0.28, green: 0.34, blue: 0.45, alpha: 1)
let blue = NSColor(srgbRed: 0.11, green: 0.33, blue: 0.84, alpha: 1)

func rect(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) -> NSRect {
  NSRect(x: x, y: CGFloat(height) - y - h, width: w, height: h)
}

func label(_ text: String, _ x: CGFloat, _ centerY: CGFloat, _ font: NSFont, _ color: NSColor,
           centered: Bool = false) {
  let attrs: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color]
  let size = text.size(withAttributes: attrs)
  let box = rect(x - (centered ? size.width / 2 : 0), centerY - size.height / 2, size.width, size.height)
  text.draw(at: box.origin, withAttributes: attrs)
}

func tile(_ box: NSRect, _ radius: CGFloat, _ fill: NSColor, border: NSColor? = nil) {
  let shape = NSBezierPath(roundedRect: box, xRadius: radius, yRadius: radius)
  fill.setFill()
  shape.fill()
  if let border {
    border.setStroke()
    shape.lineWidth = 1
    shape.stroke()
  }
}

func symbol(_ name: String, x: CGFloat, y: CGFloat, size: CGFloat, color: NSColor) {
  let config = NSImage.SymbolConfiguration(pointSize: size, weight: .semibold)
    .applying(.init(paletteColors: [color]))
  let image = NSImage(systemSymbolName: name, accessibilityDescription: nil)!.withSymbolConfiguration(config)!
  let box = rect(x - image.size.width / 2, y - image.size.height / 2, image.size.width, image.size.height)
  image.draw(in: box)
}

func instruction(_ number: String, _ text: String, _ y: CGFloat) {
  let font = NSFont.systemFont(ofSize: 16, weight: .medium)
  let left = (CGFloat(width) - text.size(withAttributes: [.font: font]).width - 32) / 2
  blue.setFill()
  NSBezierPath(ovalIn: rect(left, y - 11, 22, 22)).fill()
  label(number, left + 11, y, .systemFont(ofSize: 13, weight: .bold), .white, centered: true)
  label(text, left + 32, y, font, ink)
}

func draw() {
  let bounds = rect(0, 0, CGFloat(width), CGFloat(height))
  NSGradient(colors: [NSColor(srgbRed: 0.88, green: 0.96, blue: 1, alpha: 1),
                      NSColor(srgbRed: 0.972, green: 0.98, blue: 1, alpha: 1),
                      NSColor(srgbRed: 0.93, green: 0.925, blue: 1, alpha: 1)])!
    .draw(in: bounds, angle: -32)
  for offset in [0, 10, 23, 39] {
    let dy = CGFloat(offset)
    let wave = NSBezierPath()
    wave.move(to: NSPoint(x: -20, y: 278 - dy))
    wave.curve(to: NSPoint(x: 780, y: 357 - dy), controlPoint1: NSPoint(x: 172, y: 545 - dy),
               controlPoint2: NSPoint(x: 557, y: 65 + dy))
    NSColor.white.withAlphaComponent(0.84 - dy / 90).setStroke()
    wave.lineWidth = 1.3
    wave.stroke()
  }

  let wordmark = NSFont.systemFont(ofSize: 31, weight: .bold)
  let rounded = NSFont(descriptor: wordmark.fontDescriptor.withDesign(.rounded)!, size: 31)!
  let start = (CGFloat(width) - "FishMeeting".size(withAttributes: [.font: rounded]).width - 69) / 2
  mark.draw(in: rect(start, 7, 64, 64))
  label("FishMeeting", start + 69, 39, rounded, ink)
  instruction("1", "将 FishMeeting 拖到右侧的「应用程序」文件夹", 85)
  for x in [204.0, 556.0] {
    tile(rect(x - 72, 112, 144, 137), 32, .white.withAlphaComponent(0.72), border: .white)
  }
  let arrow = NSBezierPath()
  let axis = CGFloat(height) - 169
  arrow.move(to: NSPoint(x: 344, y: axis))
  arrow.line(to: NSPoint(x: 427, y: axis))
  arrow.move(to: NSPoint(x: 411, y: axis + 16))
  arrow.line(to: NSPoint(x: 427, y: axis))
  arrow.line(to: NSPoint(x: 411, y: axis - 16))
  arrow.lineCapStyle = .round
  arrow.lineJoinStyle = .round
  arrow.lineWidth = 5
  blue.setStroke()
  arrow.stroke()
  for i in 0..<3 {
    blue.withAlphaComponent(CGFloat(i + 1) / 5).setFill()
    NSBezierPath(ovalIn: rect(305 + CGFloat(i) * 13, 166.5, 5, 5)).fill()
  }
  instruction("2", "拷贝完成后，从「应用程序」打开 FishMeeting", 278)

  // The route is a conditional illustration, not an extra installer or a command.
  tile(rect(24, 308, 712, 185), 23, .white.withAlphaComponent(0.94), border: .white)
  if CommandLine.arguments.contains("--distribution") {
    label("开始第一场会议", 48, 337, .systemFont(ofSize: 17, weight: .semibold), ink)
    label("首次打开时，根据提示选择模型和语音服务。", 48, 366, .systemFont(ofSize: 14), secondary)
    tile(rect(46, 387, 531, 50), 12, blue.withAlphaComponent(0.058))
    symbol("waveform", x: 71, y: 412, size: 18, color: blue)
    label("电脑声音", 90, 412, .systemFont(ofSize: 14, weight: .medium), ink)
    symbol("mic", x: 222, y: 412, size: 16, color: blue)
    label("麦克风", 242, 412, .systemFont(ofSize: 14, weight: .medium), ink)
    symbol("macwindow", x: 375, y: 412, size: 16, color: blue)
    label("会议画面", 396, 412, .systemFont(ofSize: 14, weight: .medium), ink)
    label("使用录音或窗口采集时，按系统提示允许访问。", 48, 463, .systemFont(ofSize: 13), secondary)
    secondary.withAlphaComponent(0.15).setFill()
    rect(599, 333, 1, 135).fill()
    return
  }
  label("首次打开时，如果提示无法验证开发者", 48, 337, .systemFont(ofSize: 17, weight: .semibold), ink)
  label("本版未使用 Apple Developer ID 签名，未经公证。请先确认安装包来自项目发布页。", 48, 365,
        .systemFont(ofSize: 13), secondary)
  tile(rect(46, 387, 531, 50), 12, blue.withAlphaComponent(0.058))
  symbol("gearshape.fill", x: 72, y: 412, size: 17, color: secondary)
  label("系统设置", 90, 412, .systemFont(ofSize: 14, weight: .medium), ink)
  symbol("hand.raised.fill", x: 214, y: 412, size: 16, color: blue)
  label("隐私与安全性", 232, 412, .systemFont(ofSize: 14, weight: .medium), ink)
  label("仍要打开", 401, 412, .systemFont(ofSize: 14, weight: .semibold), blue, centered: true)
  label("打开", 527, 412, .systemFont(ofSize: 14, weight: .semibold), blue, centered: true)
  for x in [174.0, 345.0, 470.0] {
    symbol("chevron.right", x: x, y: 412, size: 11, color: secondary)
  }
  label("若提示「已损坏」，双击右侧「安装说明」，查看终端命令。", 48, 463,
        .systemFont(ofSize: 13), secondary)
  secondary.withAlphaComponent(0.15).setFill()
  rect(599, 333, 1, 135).fill()
}

for scale in [1, 2] {
  let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width * scale,
    pixelsHigh: height * scale, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true,
    isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
  bitmap.size = NSSize(width: width, height: height)
  NSGraphicsContext.saveGraphicsState()
  NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
  NSGraphicsContext.current?.imageInterpolation = .high
  draw()
  NSGraphicsContext.restoreGraphicsState()
  try bitmap.representation(using: .png, properties: [:])!.write(
    to: output.appendingPathComponent(scale == 1 ? "installer.png" : "installer@2x.png"))
}
