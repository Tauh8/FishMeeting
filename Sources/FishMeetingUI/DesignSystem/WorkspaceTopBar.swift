import SwiftUI

/// Keep a consistent toolbar baseline across all workspace destinations.
public struct WorkspaceTopBar<Trailing: View>: View {
  let title: String
  /// 页名右边那句小字:首页的日期、会议库的「N 场」。没有就不画。
  var detail: String?
  @ViewBuilder var trailing: () -> Trailing

  public init(
    _ title: String,
    detail: String? = nil,
    @ViewBuilder trailing: @escaping () -> Trailing
  ) {
    self.title = title
    self.detail = detail
    self.trailing = trailing
  }

  public var body: some View {
    HStack(spacing: Tokens.V1.Space.sm) {
      Text(title)
        .font(Tokens.V1.Text.barTitle.font)
        .foregroundStyle(Tokens.V1.Color.ink)
        .fixedSize()
      if let detail, !detail.isEmpty {
        Text(detail)
          .font(Tokens.V1.Text.meta.font)
          .foregroundStyle(Tokens.V1.Color.ink3)
          .fixedSize()
      }
      Spacer(minLength: Tokens.V1.Space.sm)
      trailing()
    }
    .padding(.horizontal, Tokens.V1.Space.lg)
    // 固定 52,不用 minHeight:切页时那条横线不能跳。
    .frame(height: Tokens.V1.Size.barHeight)
    .background(Tokens.V1.Color.paper.opacity(0.84)).background(.bar)
    // 线画在栏内底边:跟着栏的背景与横向范围走,三页才对得齐。
    .overlay(alignment: .bottom) {
      Rectangle()
        .fill(Tokens.V1.Color.rule)
        .frame(height: 0.5)
    }
  }
}

extension WorkspaceTopBar where Trailing == EmptyView {
  public init(_ title: String, detail: String? = nil) {
    self.init(title, detail: detail, trailing: { EmptyView() })
  }
}
