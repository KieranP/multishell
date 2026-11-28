import MultishellCore
import SwiftUI

/// What a column holds, under a hairline at its foot: the sidebar's counts and
/// the Files panel's, one height and one caption between them.
struct PanelFooter<Accessory: View>: View {
  let text: String
  let palette: AreaPalette
  let metrics: UIMetrics
  @ViewBuilder let accessory: () -> Accessory

  var body: some View {
    HStack(spacing: 8) {
      Text(text)
        .font(metrics.font(size: metrics.caption))
        .foregroundStyle(palette.textTertiary)
        .lineLimit(1)
      accessory()
      Spacer(minLength: 0)
    }
    .padding(.horizontal, UIMetrics.panelSideInset)
    .frame(height: UIMetrics.panelFooterHeight)
    .hairline(.top, palette)
  }
}

extension PanelFooter where Accessory == EmptyView {
  init(text: String, palette: AreaPalette, metrics: UIMetrics) {
    self.init(text: text, palette: palette, metrics: metrics) { EmptyView() }
  }
}
