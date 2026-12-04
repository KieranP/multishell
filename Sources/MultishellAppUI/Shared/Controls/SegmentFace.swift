import MultishellCore
import SwiftUI

/// One segment's face, the selected one on its section's pill: shared by a
/// `SegmentedSwitch` and a toggle drawn as a single segment.
struct SegmentFace<Content: View>: View {
  private static var height: Double { 18 }

  let isSelected: Bool
  let palette: AreaPalette
  let metrics: UIMetrics
  /// Shares the well's width with its siblings rather than hugging its title.
  var fillsWidth = false
  @ViewBuilder let content: () -> Content
  /// A disabled switch greys out rather than hiding, so its bar keeps its width.
  @Environment(\.isEnabled) private var isEnabled

  private var textColor: Color {
    guard isEnabled else { return palette.textTertiary }
    return isSelected ? palette.text : palette.textSecondary
  }

  var body: some View {
    content()
      .font(metrics.font(size: metrics.caption, weight: isSelected ? .semibold : .regular))
      .foregroundStyle(textColor)
      .padding(.horizontal, 8)
      .frame(maxWidth: fillsWidth ? .infinity : nil)
      .frame(height: Self.height)
      .background(
        isSelected ? palette.color(.selectionBackground) : .clear,
        in: RoundedRectangle(cornerRadius: 4),
      )
      .contentShape(.rect)
  }
}
