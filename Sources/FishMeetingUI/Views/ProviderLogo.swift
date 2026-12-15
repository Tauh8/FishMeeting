import AppKit
import FishMeetingCore
import SwiftUI

/// Bundled originals, including a white ground for dark monochrome marks.
struct ProviderLogo: View {
  let id: String
  var size: CGFloat

  private static let images: [String: NSImage] = {
    let files = [
      "deepseek": "deepseek-color", "qwen": "bailian-color", "glm": "zhipu-color",
      "volcengine-ark": "volcengine-color", "openai": "openai", "gemini": "gemini-color",
      "kimi": "kimi-color", "siliconflow": "siliconcloud-color", "openrouter": "openrouter-color",
      "xai": "grok", AnthropicMessagesContract.providerID: "claude-color",
      ChatGPTPlanContract.providerID: "openai"
    ]
    return files.compactMapValues { file in
      Bundle.main.url(forResource: file, withExtension: "png", subdirectory: "ProviderLogos")
        .flatMap(NSImage.init(contentsOf:))
    }
  }()

  var body: some View {
    let shape = RoundedRectangle(cornerRadius: size * 0.27, style: .continuous)
    Group {
      if let logo = Self.images[id] {
        Image(nsImage: logo).resizable().scaledToFit().padding(size * 0.14)
      } else {
        Image(systemName: "point.3.connected.trianglepath.dotted")
          .font(.system(size: size * 0.57, weight: .medium))
          .foregroundStyle(Color.indigo)
      }
    }
    .frame(width: size, height: size)
    .background(.white, in: shape)
    .overlay(shape.strokeBorder(.black.opacity(0.065)))
    .accessibilityHidden(true)
  }
}

struct ProviderTabRail: View {
  let providers: [ProviderDescriptor]
  let current: String
  let select: (ProviderDescriptor) -> Void
  @State private var hovered: String?

  private func label(_ provider: ProviderDescriptor) -> String {
    switch provider.id {
    case "custom-openai-compatible": "自定义服务"
    case "siliconflow": "硅基流动"
    case "kimi": "Kimi"
    case "anthropic": "Claude"
    case "gemini": "Gemini"
    case "chatgpt-plan": "ChatGPT 账户"
    default: provider.displayName
    }
  }

  var body: some View {
    VStack(alignment: .leading, spacing: 12) {
      Text("添加服务商").font(.system(size: 16, weight: .semibold))
        .padding(.leading, 20).padding(.top, 21)
      ScrollView {
        VStack(spacing: 2) {
          ForEach(providers) { provider in
            let selected = current == provider.id
            Button {
              select(provider)
            } label: {
              HStack(spacing: 10) {
                ProviderLogo(id: provider.id, size: 31)
                Text(label(provider)).font(.system(size: 13, weight: selected ? .semibold : .medium))
                  .lineLimit(1)
                Spacer(minLength: 0)
                if selected { Image(systemName: "chevron.right").font(.system(size: 10, weight: .bold)) }
              }
              .foregroundStyle(selected ? Tokens.V1.Color.accent : Tokens.V1.Color.ink2)
              .padding(.horizontal, 9).frame(height: 41)
              .background(selected ? Tokens.V1.Color.accentSoft :
                (hovered == provider.id ? Tokens.V1.Color.raised : .clear),
                in: RoundedRectangle(cornerRadius: 11, style: .continuous))
              .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onHover { inside in
              if inside { hovered = provider.id } else if hovered == provider.id { hovered = nil }
            }
            .accessibilityLabel(provider.displayName)
            .accessibilityAddTraits(selected ? .isSelected : [])
            .runtimeAccessibilityIdentifier("settings.channel.editor.provider.\(provider.id)")
          }
        }.padding(.horizontal, 10).padding(.bottom, 10)
      }
    }
    .frame(width: 187)
    .background(Tokens.V1.Color.paper)
    .runtimeAccessibilityIdentifier("settings.channel.editor.provider")
  }
}
