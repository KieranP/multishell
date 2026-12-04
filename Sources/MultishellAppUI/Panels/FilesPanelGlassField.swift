import MultishellCore
import SwiftUI

/// A panel page's field with its glass before it and a clear button after: the
/// Files filter's and the Search page's query.
struct FilesPanelGlassField: View {
  let text: Binding<String>
  let prompt: String
  let clearHelp: String
  let theme: Theme
  let metrics: UIMetrics
  let isFocused: FocusState<Bool>.Binding
  var step: ((CycleDirection) -> Void)?
  var submit: (() -> Void)?

  var body: some View {
    HStack(spacing: 6) {
      Image(systemName: "magnifyingglass")
        .font(metrics.font(size: metrics.small))
        .foregroundStyle(theme.filesPanel.textTertiary)
        .accessibilityHidden(true)
      PanelTextField(
        text: text,
        prompt: prompt,
        fontSize: metrics.secondary,
        palette: theme.filesPanel,
        metrics: metrics,
        isFocused: isFocused,
        step: step,
        submit: submit,
      )
      if !text.wrappedValue.isEmpty {
        ClearFieldButton(help: clearHelp, palette: theme.filesPanel, metrics: metrics) {
          text.wrappedValue = ""
        }
      }
    }
  }
}
