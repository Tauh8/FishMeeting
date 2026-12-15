import SwiftUI

/// A quiet current behind the mark, with a clear reading area at the leading edge.
struct HomeEntryArtwork: View {
  @Environment(\.colorScheme) private var scheme
  @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

  var body: some View {
    ZStack {
      LinearGradient(colors: [
        Tokens.V1.Color.raised,
        Color(light: 0xf7faff, dark: 0x1b253b),
        Color(light: 0xe2eeff, dark: 0x1c3059),
        Color(light: 0xe5e1ff, dark: 0x30295d)
      ], startPoint: .leading, endPoint: .trailing)
      if !reduceTransparency {
        RadialGradient(colors: [Color.cyan.opacity(0.21), .clear],
                       center: .init(x: 0.77, y: 0.04), startRadius: 0, endRadius: 218)
        Canvas { context, size in
          let w = size.width, h = size.height
          func point(_ x: CGFloat, _ y: CGFloat) -> CGPoint { .init(x: x * w, y: y * h) }
          for i in 0..<3 {
            let shift = CGFloat(i) * 0.055
            var wave = Path()
            wave.move(to: point(0.34, 1.10))
            wave.addCurve(to: point(0.80, 0.39 + shift), control1: point(0.64, 1 - shift),
                          control2: point(0.55 + shift, 0.15 + shift))
            wave.addCurve(to: point(1.1, 0.10 - shift), control1: point(0.99, 0.59 + shift),
                          control2: point(0.99, 0.12 + shift))
            let tint = [Color.cyan, Color.blue, Color.purple][i]
            context.stroke(wave, with: .color(.white.opacity(scheme == .dark ? 0.16 : 0.52)), lineWidth: 1.2)
            wave.addLine(to: point(1.1, 1.1))
            wave.closeSubpath()
            context.fill(wave, with: .linearGradient(Gradient(colors: [tint.opacity(0.11), .clear]),
              startPoint: point(0.78, 0.38), endPoint: point(0.68, 0.83)))
          }
        }
        .mask(LinearGradient(stops: [.init(color: .clear, location: 0.44),
                                      .init(color: .black, location: 0.74)],
                             startPoint: .leading, endPoint: .trailing))
      }
    }
    .allowsHitTesting(false).accessibilityHidden(true)
  }
}

struct HomeFish: View {
  var body: some View {
    GeometryReader { geo in
      let center = CGPoint(x: geo.size.width * 0.5, y: geo.size.height * 0.49)
      let side = min(184, geo.size.height * 1.04, geo.size.width * 0.56)
      ZStack {
        BrandMark(side: side)
          .shadow(color: Color.blue.opacity(0.17), radius: 11, y: 9)
          .position(center)
        ForEach(0..<3, id: \.self) { i in
          let d = [10.0, 17.0, 7.0][i]
          Circle()
            .fill(LinearGradient(colors: [.white.opacity(0.85), Color.cyan.opacity(0.18)],
                                 startPoint: .topLeading, endPoint: .bottomTrailing))
            .overlay(Circle().stroke(.white.opacity(0.86), lineWidth: 1.25))
            .frame(width: d, height: d)
            .position(x: center.x + side * [0.55, 0.64, 0.58][i],
                      y: center.y - side * [0.10, 0.215, 0.33][i])
        }
      }
    }
    .frame(minHeight: 116)
    .accessibilityHidden(true).allowsHitTesting(false)
  }
}
