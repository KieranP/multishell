import MultishellAppCore
import MultishellCore
import SwiftUI

/// Settings > Appearance: the theme, the terminal and file fonts, and the UI
/// font, whose size every chrome measurement is derived from.
struct AppAppearancePage: View {
  let model: AppModel

  /// The cached list, so building this view is not a walk over every family
  /// on the machine; Refresh asks again for someone who just installed one.
  @State private var fonts = InstalledFonts.detection

  var body: some View {
    SettingsForm {
      SettingsGroup(t("appearance.section-theme")) {
        InfoLabeledContent(t("appearance.theme"), info: t("appearance.theme-info")) {
          SettingsPopUp(
            label: t("appearance.theme"),
            selection: model.themeBinding,
            title: model.currentTheme.name,
          ) {
            ForEach(model.themes) { Text($0.name).tag($0.id) }
          }
          EmptyGlyphSlot()
        }
        InfoLabeledContent(t("appearance.theme-files"), info: t("appearance.theme-files-info")) {
          Button(t("appearance.open-folder")) { model.revealThemesFolder() }
          SettingsSymbolButton.refresh(help: t("appearance.reload-themes")) {
            Task { await model.reloadThemes() }
          }
        }
      }

      SettingsGroup(t("appearance.section-terminal")) {
        DetectionPicker(
          label: t("appearance.terminal-font"),
          selection: model.terminalFontBinding,
          options: fonts.options(selected:),
          refresh: { fonts = InstalledFonts.refresh() },
          info: t("appearance.font-info"),
        )
        sizeRow(
          t("appearance.terminal-size"),
          value: model.settingBinding(
            \.appearance.terminalFontSize,
            write: model.setTerminalFontSize,
          ),
          range: Appearance.terminalFontSizes,
          info: t("appearance.terminal-size-info"),
        )
      }

      SettingsGroup(t("appearance.section-file-tabs")) {
        DetectionPicker(
          label: t("appearance.file-font"),
          selection: model.fileFontBinding,
          options: fonts.options(selected:),
          refresh: { fonts = InstalledFonts.refresh() },
          info: t("appearance.file-font-info"),
        )
        sizeRow(
          t("appearance.file-size"),
          value: model.settingBinding(\.appearance.fileFontSize, write: model.setFileFontSize),
          range: Appearance.fileFontSizes,
          info: t("appearance.file-size-info"),
        )
      }

      SettingsGroup(t("appearance.section-interface")) {
        DetectionPicker(
          label: t("appearance.ui-font"),
          selection: model.uiFontBinding,
          options: fonts.uiFontOptions(selected:),
          refresh: { fonts = InstalledFonts.refresh() },
          info: t("appearance.ui-font-info"),
        )
        sizeRow(
          t("appearance.ui-size"),
          value: model.settingBinding(\.appearance.uiFontSize, write: model.setUIFontSize),
          range: Appearance.uiFontSizes,
          info: t("appearance.ui-size-info"),
        )
      }
    }
  }

  private func sizeRow(
    _ label: String,
    value: Binding<Double>,
    range: ClosedRange<Double>,
    info: String,
  ) -> some View {
    InfoLabeledContent(label, info: info) {
      Slider(value: value, in: range, step: 1)
      Text(t("appearance.points", Int(value.wrappedValue)))
        .monospacedDigit()
        .frame(width: 40, alignment: .trailing)
    }
  }
}
