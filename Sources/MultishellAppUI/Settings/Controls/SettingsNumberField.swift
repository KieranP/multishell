import SwiftUI

/// A whole number typed into a settings row, never grouped, a port read as
/// "3,000" being no port. Every field keeps its unit's slot, so they line up.
struct SettingsNumberField: View {
  private let label: String
  @Binding private var value: Int
  private let unit: String?

  var body: some View {
    HStack(spacing: UIMetrics.settingsControlSpacing) {
      TextField(label, value: $value, format: .number.grouping(.never))
        .frame(width: 60)
        .multilineTextAlignment(.trailing)
      Text(unit ?? "")
        .lineLimit(1)
        .frame(width: UIMetrics.settingsUnitWidth, alignment: .leading)
        .accessibilityHidden(unit == nil)
    }
  }

  init(_ label: String, value: Binding<Int>, unit: String? = nil) {
    self.label = label
    self._value = value
    self.unit = unit
  }
}
