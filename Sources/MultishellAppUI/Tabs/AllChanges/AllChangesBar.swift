import MultishellAppCore
import MultishellCore
import SwiftUI

/// The All changes tab's bar: its title, how many files and lines changed,
/// the arrows stepping across files, the switches every file tab has, and its menu.
struct AllChangesBar: View {
  let model: AppModel
  let tab: AllChangesTab
  let document: AllChangesDocument?
  let theme: Theme

  var body: some View {
    let palette = theme.fileTab
    HStack(spacing: 6) {
      Text(model.title(of: tab))
        .fontWeight(.semibold)
        .foregroundStyle(palette.text)
        .lineLimit(1)
      if let document {
        Text(AllChangesText.fileCount(document.sections.count))
          .foregroundStyle(palette.textTertiary)
          .lineLimit(1)
        if !document.lineCounts.isEmpty {
          FileLineCountsText(
            counts: document.lineCounts,
            theme: theme,
            size: model.metrics.caption,
            showsZeroSides: false,
          )
        }
      }
      Spacer(minLength: 8)
      if document?.hasChanges == true {
        ChangeStepButtons(model: model, tabID: tab.id, palette: palette)
      }
      if model.offersChangeScopeSwitch(in: tab.worktreeID) {
        ChangeScopeSwitch(model: model, palette: palette)
      }
      FileTabLayoutSwitch(
        model: model,
        selection: FileTabLayoutSwitch.allChangesSelection(in: model),
        palette: palette,
      )
      actionsMenu(palette: palette)
    }
    .fileTabBarFace(palette: palette, metrics: model.metrics)
  }

  /// Where a file tab's bar ends in its file's menu, so both bars end alike.
  private func actionsMenu(palette: AreaPalette) -> some View {
    let expands = model.isEveryAllChangesFileCollapsed(in: tab.id)
    return HeaderActionsMenu(help: t("all-changes.actions"), palette: palette) {
      Button(expands ? t("all-changes.expand-all") : t("all-changes.collapse-all")) {
        model.toggleEveryAllChangesFileCollapsed(in: tab.id)
      }
      .disabled(document?.sections.isEmpty != false)
    }
  }
}
