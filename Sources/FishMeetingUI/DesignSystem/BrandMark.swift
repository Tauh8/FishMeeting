import AppKit
import SwiftUI

enum FishStyle {
  static let action = LinearGradient(
    colors: [Color(red: 0.06, green: 0.39, blue: 0.92), Color(red: 0.21, green: 0.32, blue: 0.92),
             Color(red: 0.41, green: 0.28, blue: 0.86)],
    startPoint: .leading, endPoint: .trailing)
  static let wordmark = LinearGradient(
    colors: [Color(light: 0x1263c7, dark: 0x7bd6ff), Tokens.V1.Color.accent, Tokens.V1.Color.iris],
    startPoint: .topLeading, endPoint: .bottomTrailing)
  static let shadow = Color(light: 0x24497e, dark: 0x000000)

  static var panel: RoundedRectangle { RoundedRectangle(cornerRadius: 24, style: .continuous) }
}

struct BrandMark: View {
  private static let image = Bundle.main.image(forResource: "FishMeetingMark")
  var side = Tokens.V1.Size.railBrand

  var body: some View {
    Group {
      if let image = Self.image {
        Image(nsImage: image).resizable().interpolation(.high).scaledToFit()
      } else {
        Image(systemName: "fish.fill").resizable().scaledToFit().foregroundStyle(FishStyle.wordmark)
      }
    }
    .frame(width: side, height: side)
    .rotationEffect(.degrees(-7))
    .accessibilityHidden(true)
  }
}

/// Shared action row in the home shortcuts. Show a distinct hit area even with reduced transparency.
struct FishQuickAction: View {
  let symbol: String
  let title: String
  let detail: String
  let tint: Color

  var body: some View {
    HStack(spacing: 13) {
      Image(systemName: symbol).font(.system(size: 18, weight: .medium))
        .foregroundStyle(tint).frame(width: 37, height: 37)
        .background(tint.opacity(0.10), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
      VStack(alignment: .leading, spacing: 3) {
        Text(title).font(.system(size: 14, weight: .semibold)).foregroundStyle(Tokens.V1.Color.ink)
        Text(detail).font(.system(size: 12)).foregroundStyle(Tokens.V1.Color.ink3)
          .lineLimit(3).fixedSize(horizontal: false, vertical: true)
      }
      Spacer(minLength: 0)
      Image(systemName: "chevron.right").font(.system(size: 11, weight: .semibold))
        .foregroundStyle(Tokens.V1.Color.ink4)
    }
    .padding(.horizontal, 16).padding(.vertical, 13)
    .frame(maxWidth: .infinity, minHeight: 68, alignment: .leading)
    .contentShape(Rectangle())
  }
}

struct FishActionStyle: ButtonStyle {
  func makeBody(configuration: Configuration) -> some View {
    Row(configuration: configuration)
  }

  private struct Row: View {
    let configuration: ButtonStyleConfiguration
    @State private var hovering = false
    var body: some View {
      configuration.label.background(Tokens.V1.Color.accent.opacity(
        configuration.isPressed ? 0.14 : (hovering ? 0.06 : 0)))
        .onHover { hovering = $0 }
    }
  }
}
