import MultishellAppCore
import MultishellCore
import SwiftUI

/// A comment card's Edit, Delete or Dismiss glyph, lit under the pointer as
/// the app's glyph buttons are.
struct ReviewCardActionButton<Glyph: Shape>: View {
  private static var horizontalPadding: Double { 6 }
  private static var verticalPadding: Double { 2 }
  private static var gridLineWidth: Double { 1.5 }

  let help: String
  let glyph: Glyph
  let metrics: UIMetrics
  let theme: Theme
  let action: () -> Void

  @State private var isHovered = false

  private var side: Double { metrics.bodySize }

  var body: some View {
    PlainGlyphButton(help: help, action: action) {
      glyph
        .stroke(
          style: StrokeStyle(
            lineWidth: side * Self.gridLineWidth / GlyphGrid.side,
            lineCap: .round,
            lineJoin: .round,
          )
        )
        .frame(width: side, height: side)
        .accessibilityHidden(true)
        .padding(.horizontal, Self.horizontalPadding)
        .padding(.vertical, Self.verticalPadding)
        .glyphHover(
          isHovered,
          palette: theme.fileTab,
          resting: theme.fileTab.textSecondary,
          // The card is already on the fill.
          litFill: theme.fileTab.color(ChipOnFill.colorKey(in: .fileTab, of: theme)),
        )
    }
    .fixedSize()
    .tracksHover($isHovered)
  }
}
