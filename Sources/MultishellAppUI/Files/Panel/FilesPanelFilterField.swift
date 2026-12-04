import MultishellAppCore
import MultishellCore
import SwiftUI

/// The panel's filter: a substring of the path, folded as the sidebar folds,
/// with `accessory` beside its well.
struct FilesPanelFilterField<Accessory: View>: View {
  let model: AppModel
  let worktreeID: Worktree.ID
  let theme: Theme
  @ViewBuilder let accessory: () -> Accessory

  @FocusState private var isFocused: Bool

  var body: some View {
    let metrics = model.metrics
    let text = Binding(
      get: { model.filesPanelState(of: worktreeID).filterText },
      set: { model.setFilesPanelFilterText($0, in: worktreeID) },
    )
    HStack(spacing: UIMetrics.filesPanelFilterAccessoryGap) {
      FilesPanelGlassField(
        text: text,
        prompt: t("files-panel.filter"),
        clearHelp: t("files-panel.clear-filter"),
        theme: theme,
        metrics: metrics,
        isFocused: $isFocused,
      )
      .filterWell(palette: theme.filesPanel, metrics: metrics, listSideInset: 0)
      accessory()
    }
    .padding(.horizontal, UIMetrics.filesPanelListSideInset)
    .padding(.top, UIMetrics.filesPanelFieldTopInset)
    .padding(.bottom, UIMetrics.filesPanelFieldBottomInset)
  }
}
