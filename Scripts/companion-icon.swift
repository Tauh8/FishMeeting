import AppKit

// Render the original mark onto a light macOS tile. Use one source for all ten iconset sizes.
let folder = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
guard let mark = NSImage(contentsOfFile: "Support/Brand/FishMeeting.png") else {
  fatalError("Missing FishMeeting mark")
}
for base in [16, 32, 128, 256, 512] {
  for ratio in [1, 2] {
    let size = base * ratio
    let bitmap = NSBitmapImageRep(
      bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8, samplesPerPixel: 4,
      hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    let context = NSGraphicsContext(bitmapImageRep: bitmap)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = context
    let scale = CGFloat(size) / 1024
    let cg = context.cgContext
    cg.scaleBy(x: scale, y: scale)
    cg.interpolationQuality = .high
    let tile = NSBezierPath(roundedRect: NSRect(x: 100, y: 100, width: 824, height: 824),
                            xRadius: 186, yRadius: 186)
    cg.saveGState()
    cg.setShadow(offset: CGSize(width: 0, height: -12 * scale), blur: 22 * scale,
                 color: NSColor.black.withAlphaComponent(0.22).cgColor)
    NSColor.white.setFill()
    tile.fill()
    cg.restoreGState()
    NSGradient(colors: [.white, NSColor(srgbRed: 0.944, green: 0.969, blue: 1, alpha: 1),
                        NSColor(srgbRed: 0.835, green: 0.866, blue: 1, alpha: 1)])!
      .draw(in: tile, angle: -72)
    NSColor.white.withAlphaComponent(0.92).setStroke()
    tile.lineWidth = 5
    tile.stroke()
    let side: CGFloat = size <= 32 ? 776 : 724
    cg.translateBy(x: 512, y: 518)
    cg.rotate(by: 0.105)
    cg.setShadow(offset: CGSize(width: 0, height: -14 * scale), blur: 15 * scale,
                 color: NSColor.systemBlue.withAlphaComponent(0.22).cgColor)
    mark.draw(in: NSRect(x: -side/2, y: -side/2, width: side, height: side),
              from: .zero, operation: .sourceOver, fraction: 1)
    NSGraphicsContext.restoreGraphicsState()
    let name = "icon_\(base)x\(base)" + (ratio == 2 ? "@2x" : "") + ".png"
    try bitmap.representation(using: .png, properties: [:])!.write(to: folder.appendingPathComponent(name))
  }
}
