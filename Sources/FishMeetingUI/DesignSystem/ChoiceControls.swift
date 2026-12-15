import SwiftUI

/// A short set of choices, all visible without opening a menu.
struct ChoiceGrid<Value: Hashable>: View {
  let label: String
  @Binding var selection: Value
  let options: [(Value, String)]
  var columns = 4
  @State private var hovered: Value?

  var body: some View {
    LazyVGrid(columns: Array(repeating: GridItem(.flexible(minimum: 46), spacing: 6), count: columns), spacing: 6) {
      ForEach(options, id: \.0) { value, title in
        let active = selection == value
        Button { selection = value } label: {
          Text(title)
            .font(.system(size: 13, weight: active ? .semibold : .medium))
            .foregroundStyle(active ? Tokens.V1.Color.accent : Tokens.V1.Color.ink2)
            .lineLimit(1).minimumScaleFactor(0.85)
            .frame(maxWidth: .infinity, minHeight: 31)
            .background(active ? Tokens.V1.Color.accentSoft :
                          (hovered == value ? Tokens.V1.Color.paper3 : Tokens.V1.Color.paper),
                        in: RoundedRectangle(cornerRadius: 9))
            .overlay {
              if active {
                RoundedRectangle(cornerRadius: 9).strokeBorder(Tokens.V1.Color.accent.opacity(0.38))
              }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { inside in hovered = inside ? value : nil }
        .accessibilityAddTraits(active ? .isSelected : [])
      }
    }
    .accessibilityElement(children: .contain)
    .accessibilityLabel(label)
  }
}

/// A searchable SwiftUI panel for a variable number of choices. Selection is
/// committed only on a row click. Dismissing the panel leaves the value intact.
struct ChoiceList<Value: Hashable>: View {
  let label: String
  @Binding var selection: Value
  let options: [(Value, String)]
  @State private var showing = false
  @State private var query = ""

  private var valueLabel: String {
    options.first { $0.0 == selection }?.1 ?? label
  }

  var body: some View {
    Button { query = ""; showing.toggle() } label: {
      HStack(spacing: 7) {
        Text(valueLabel).lineLimit(1).truncationMode(.middle)
        Spacer(minLength: 0)
        Image(systemName: "list.bullet").font(.system(size: 12, weight: .medium))
          .foregroundStyle(Tokens.V1.Color.accent)
      }
      .font(.system(size: 13, weight: .medium))
      .padding(.horizontal, 10).frame(height: 31)
      .background(Tokens.V1.Color.paper, in: RoundedRectangle(cornerRadius: 9))
      .overlay(RoundedRectangle(cornerRadius: 9).strokeBorder(Tokens.V1.Color.rule))
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain).help(valueLabel)
    .accessibilityLabel(label).accessibilityValue(valueLabel)
    .popover(isPresented: $showing, arrowEdge: .bottom) {
      let results = options.filter { query.isEmpty || $0.1.localizedCaseInsensitiveContains(query) }
      VStack(alignment: .leading, spacing: 10) {
        Text(label).font(.headline).padding(.horizontal, 5)
        if options.count > 6 {
          TextField("搜索\(label)", text: $query).textFieldStyle(.roundedBorder)
        }
        if results.isEmpty {
          Text("没有匹配项").foregroundStyle(Tokens.V1.Color.ink3).padding(10)
        } else {
          ScrollView {
            LazyVStack(spacing: 4) {
              ForEach(results, id: \.0) { value, title in
                let selected = value == selection
                Button { showing = false; selection = value } label: {
                  HStack(spacing: 9) {
                    Circle().fill(selected ? Tokens.V1.Color.accent : Tokens.V1.Color.controlRule)
                      .frame(width: 7, height: 7)
                    Text(title).font(.system(size: 13, weight: selected ? .semibold : .regular))
                      .foregroundStyle(selected ? Tokens.V1.Color.accent : Tokens.V1.Color.ink)
                      .lineLimit(1).truncationMode(.middle)
                    Spacer(minLength: 0)
                  }
                  .padding(.horizontal, 11).frame(height: 34)
                  .background(selected ? Tokens.V1.Color.accentSoft : Tokens.V1.Color.paper,
                              in: RoundedRectangle(cornerRadius: 9))
                  .contentShape(Rectangle())
                }
                .buttonStyle(.plain).help(title)
                .accessibilityAddTraits(selected ? .isSelected : [])
              }
            }
          }
          .frame(height: CGFloat(min(results.count, 7)) * 38)
        }
      }
      .padding(14).frame(width: 310).background(Tokens.V1.Color.raised)
    }
  }
}

/// Existing form rows may supply their own actions and disabled states.
struct ChoiceActions<Content: View, Label: View>: View {
  @ViewBuilder let content: () -> Content
  @ViewBuilder let label: () -> Label
  @State private var showing = false

  var body: some View {
    Button { showing.toggle() } label: { label() }
      .buttonStyle(.plain)
      .popover(isPresented: $showing, arrowEdge: .bottom) {
        ViewThatFits(in: .vertical) {
          rows
          ScrollView { rows }.frame(height: 300)
        }
        .frame(width: 290).frame(maxHeight: 320)
        .padding(10).background(Tokens.V1.Color.raised)
      }
  }

  private var rows: some View {
    VStack(alignment: .leading, spacing: 4) { content() }
      .buttonStyle(ChoiceActionStyle { showing = false })
      .fixedSize(horizontal: false, vertical: true)
  }
}

private struct ChoiceActionStyle: PrimitiveButtonStyle {
  let close: () -> Void

  func makeBody(configuration: Configuration) -> some View {
    Button { close(); configuration.trigger() } label: {
      configuration.label
        .font(.system(size: 13, weight: .medium))
        .multilineTextAlignment(.leading)
        .padding(.horizontal, 12).padding(.vertical, 8)
        .frame(maxWidth: .infinity, minHeight: 34, alignment: .leading)
        .background(Tokens.V1.Color.paper, in: RoundedRectangle(cornerRadius: 9))
        .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
  }
}
