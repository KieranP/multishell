import SwiftUI

/// A glyph button of an All changes file's header: a square hit target, lit
/// under the pointer as the app's other glyph buttons are.
struct AllChangesGlyphButton<Glyph: View>: View {
  let help: String
  let palette: AreaPalette
  let litFill: Color
  let action: () -> Void
  @ViewBuilder let glyph: () -> Glyph

  @State private var isHovered = false

  var body: some View {
    PlainGlyphButton(help: help, action: action) {
      glyph()
        .accessibilityHidden(true)
        .frame(
          width: UIMetrics.allChangesGlyphButtonSide,
          height: UIMetrics.allChangesGlyphButtonSide,
        )
        .glyphHover(
          isHovered,
          palette: palette,
          resting: palette.textSecondary,
          litFill: litFill,
        )
    }
    .tracksHover($isHovered)
  }
}
