import MultishellCore
import SwiftUI

/// One of the Search field's switches, its letters Zed's: `Aa`, `wd` underlined, `.*`.
struct SearchPageToggle: View {
  private static let width: Double = 22
  private static let height: Double = 18

  let label: String
  let help: String
  var isUnderlined = false
  @Binding var isOn: Bool
  let theme: Theme
  let metrics: UIMetrics

  var body: some View {
    Button {
      isOn.toggle()
    } label: {
      Text(label)
        .font(.system(size: metrics.caption, weight: .semibold, design: .monospaced))
        .underline(isUnderlined)
        .foregroundStyle(isOn ? theme.filesPanel.text : theme.filesPanel.textTertiary)
        .frame(width: Self.width, height: Self.height)
        .background(
          isOn ? theme.filesPanel.color(.selectionBackground) : .clear,
          in: RoundedRectangle(cornerRadius: UIMetrics.rowCornerRadius),
        )
        .contentShape(.rect)
    }
    .buttonStyle(.plain)
    .help(help)
    .accessibilityLabel(help)
    .accessibilityAddTraits(isOn ? .isSelected : [])
  }
}
