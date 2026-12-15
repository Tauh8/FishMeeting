import AppKit

// Finder icon positions are measured from the top left in points. Keep these
// in sync with dmg-settings.py. Only Finder draws the three interactive icons.
let width = 760, height = 480
let output = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let mark = NSImage(contentsOfFile: "Support/Brand/FishMeeting.png")!
let ink = NSColor(srgbRed: 0.085, green: 0.145, blue: 0.29, alpha: 1)
let blue = NSColor(srgbRed: 0.155, green: 0.37, blue: 0.85, alpha: 1)
func rect(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) -> NSRect {
  NSRect(x: x, y: CGFloat(height) - y - h, width: w, height: h)
}
func label(_ text: String, _ x: CGFloat, _ y: CGFloat, _ font: NSFont, _ color: NSColor,
           centered: Bool = false) {
  let attrs: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color]
  let size = text.size(withAttributes: attrs)
  text.draw(at: rect(x - (centered ? size.width / 2 : 0), y, size.width, size.height).origin,
            withAttributes: attrs)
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
func draw() {
  let bounds = rect(0, 0, 760, 480)
  NSGradient(colors: [NSColor(srgbRed: 0.88, green: 0.955, blue: 1, alpha: 1),
                      NSColor(srgbRed: 0.965, green: 0.975, blue: 1, alpha: 1),
                      NSColor(srgbRed: 0.91, green: 0.895, blue: 1, alpha: 1)])!
    .draw(in: bounds, angle: -32)
  // A single open wave behind the icon shelf.
  for offset in [0, 9, 21, 36, 54] {
    let dy = CGFloat(offset)
    let wave = NSBezierPath()
    wave.move(to: NSPoint(x: -20, y: 221 - dy))
    wave.curve(to: NSPoint(x: 780, y: 291 - dy), controlPoint1: NSPoint(x: 172, y: 474 - dy),
               controlPoint2: NSPoint(x: 557, y: 29 + dy))
    NSColor.white.withAlphaComponent(0.8 - dy / 100).setStroke()
    wave.lineWidth = 1.2
    wave.stroke()
  }
  mark.draw(in: rect(235, 14, 70, 70))
  let bold = NSFont.systemFont(ofSize: 34, weight: .bold)
  label("FishMeeting", 308, 28, NSFont(descriptor: bold.fontDescriptor.withDesign(.rounded)!, size: 34)!, ink)
  label("将左侧的 FishMeeting 拖到右侧「应用程序」文件夹", 380, 88,
        .systemFont(ofSize: 16, weight: .medium), ink.withAlphaComponent(0.82), centered: true)
  for x in [196.0, 564.0] {
    tile(rect(x - 70, 130, 140, 140), 36, .white.withAlphaComponent(0.63), border: .white)
  }
  let arrow = NSBezierPath()
  arrow.move(to: NSPoint(x: 346, y: 291))
  arrow.line(to: NSPoint(x: 414, y: 291))
  arrow.move(to: NSPoint(x: 398, y: 307))
  arrow.line(to: NSPoint(x: 414, y: 291))
  arrow.line(to: NSPoint(x: 398, y: 275))
  arrow.lineCapStyle = .round
  arrow.lineJoinStyle = .round
  arrow.lineWidth = 5
  blue.setStroke()
  arrow.stroke()
  for i in 0..<3 {
    blue.withAlphaComponent(CGFloat(i + 1) / 5).setFill()
    NSBezierPath(ovalIn: rect(305 + CGFloat(i) * 13, 186.5, 5, 5)).fill()
  }
  tile(rect(24, 298, 712, 158), 24, .white.withAlphaComponent(0.88), border: .white)
  label("首次打开前", 48, 315, .systemFont(ofSize: 17, weight: .semibold), ink)
  label("此版本未经 Apple 开发者签名和公证。核对来源及 SHA-256 后，在终端执行", 48, 344,
        .systemFont(ofSize: 13), ink.withAlphaComponent(0.85))
  tile(rect(47, 373, 528, 40), 11, blue.withAlphaComponent(0.075))
  label(#"xattr -d com.apple.quarantine "/Applications/FishMeeting.app""#,
        60, 384, .monospacedSystemFont(ofSize: 13.25, weight: .medium), ink)
  label("双击右侧「安装说明」可复制命令，或查看系统设置中的打开方式。", 48, 422,
        .systemFont(ofSize: 12), ink.withAlphaComponent(0.69))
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
