import MultishellCore
import SwiftUI

/// A panel page's text under its prompt, in the panel's colours, Escape clearing it:
/// the Files filter's, the Search page's query and its paths.
struct FilesPanelTextField: View {
  let text: Binding<String>
  let prompt: String
  let fontSize: Double
  let theme: Theme
  let metrics: UIMetrics
  let isFocused: FocusState<Bool>.Binding
  var step: ((CycleDirection) -> Void)?
  var submit: (() -> Void)?

  var body: some View {
    TextField("", text: text)
      .textFieldStyle(.plain)
      .fieldPrompt(
        prompt,
        isShown: text.wrappedValue.isEmpty,
        color: theme.filesPanel.textTertiary,
      )
      .font(metrics.font(size: fontSize))
      .foregroundStyle(theme.filesPanel.text)
      .focused(isFocused)
      .fieldEditorColors(
        selection: theme.filesPanel.color(.selectionBackground),
        caret: theme.filesPanel.text,
        isFocused: isFocused.wrappedValue,
      )
      .onKeyPress(.upArrow) { stepped(.previous) }
      .onKeyPress(.downArrow) { stepped(.next) }
      .onSubmit { submit?() }
      .onExitCommand { text.wrappedValue = "" }
  }

  private func stepped(_ direction: CycleDirection) -> KeyPress.Result {
    guard let step else { return .ignored }
    step(direction)
    return .handled
  }
}
