import SwiftUI

/// The room a `SettingsSymbolButton` takes, held empty on a row without one so
/// the controls beside it line up with the rows that have it.
struct EmptyGlyphSlot: View {
  var body: some View {
    Color.clear
      .frame(width: UIMetrics.settingsGlyphButtonSide, height: UIMetrics.settingsGlyphButtonSide)
      .accessibilityHidden(true)
  }
}
