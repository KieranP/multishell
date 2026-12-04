import MultishellAppCore
import MultishellCore
import SwiftUI

/// Modified or Branch, Unified or Split and Source or Rendered as one menu, where a group
/// is too narrow for the bar's switches; see Docs/design/files/file-tabs.md.
struct FileTabViewMenu: View {
  let model: AppModel
  let tab: FileTab
  let switches: FileTabBarSwitches
  let palette: AreaPalette

  var body: some View {
    HeaderGlyphMenu(symbol: "slider.horizontal.3", help: t("file.view-options"), palette: palette) {
      if switches.offersChangeScope {
        section(
          t("files-panel.change-scope"),
          options: ChangeScopeSwitch.options,
          selection: model.settingBinding(\.changeScope, write: model.setChangeScope),
        )
      }
      if switches.offersLayout {
        section(
          t("file.layout"),
          options: FileTabLayoutSwitch.options,
          selection: FileTabLayoutSwitch.selection(in: model, for: tab),
        )
        .disabled(model.isRendered(tab))
      }
      if switches.offersRendering {
        section(
          t("file.rendering"),
          options: FileTabRenderingSwitch.options,
          selection: FileTabRenderingSwitch.selection(in: model, for: tab),
        )
      }
    }
  }

  private func section<Value: Hashable>(
    _ title: String,
    options: [(title: String, value: Value)],
    selection: Binding<Value>,
  ) -> some View {
    Section(title) {
      Picker(title, selection: selection) {
        ForEach(options.indices, id: \.self) { index in
          Text(options[index].title).tag(options[index].value)
        }
      }
      .pickerStyle(.inline)
      .labelsHidden()
    }
  }
}
