import MultishellCore
import SwiftUI

/// A panel's text under its prompt, in the panel's colours, Escape clearing it unless
/// `dismiss` is given: the sidebar's filter, the Files filter, the Search page's fields.
struct PanelTextField: View {
  let text: Binding<String>
  let prompt: String
  let fontSize: Double
  let palette: AreaPalette
  let metrics: UIMetrics
  let isFocused: FocusState<Bool>.Binding
  var step: ((CycleDirection) -> Void)?
  var submit: (() -> Void)?
  var dismiss: (() -> Void)?

  var body: some View {
    TextField("", text: text)
      .textFieldStyle(.plain)
      .fieldPrompt(
        prompt,
        isShown: text.wrappedValue.isEmpty,
        color: palette.textTertiary,
      )
      .font(metrics.font(size: fontSize))
      .foregroundStyle(palette.text)
      .focused(isFocused)
      .fieldEditorColors(
        selection: palette.color(.selectionBackground),
        caret: palette.text,
        isFocused: isFocused.wrappedValue,
      )
      .onKeyPress(.upArrow) { stepped(.previous) }
      .onKeyPress(.downArrow) { stepped(.next) }
      .onSubmit { submit?() }
      .onExitCommand {
        if let dismiss { dismiss() } else { text.wrappedValue = "" }
      }
  }

  private func stepped(_ direction: CycleDirection) -> KeyPress.Result {
    guard let step else { return .ignored }
    step(direction)
    return .handled
  }
}
