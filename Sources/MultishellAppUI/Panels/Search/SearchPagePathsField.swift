import MultishellAppCore
import MultishellCore
import SwiftUI

/// The paths the Search page looks in: git pathspecs, a `!` leaving some out.
struct SearchPagePathsField: View {
  let model: AppModel
  let worktreeID: Worktree.ID
  let theme: Theme

  @FocusState private var isFocused: Bool

  var body: some View {
    let metrics = model.metrics
    let paths = model.textSearchQueryBinding(\.paths, of: worktreeID)
    PanelTextField(
      text: paths,
      prompt: t("search-page.paths"),
      fontSize: metrics.caption,
      palette: theme.filesPanel,
      metrics: metrics,
      isFocused: $isFocused,
    )
    .help(t("search-page.paths-help"))
    .fieldWell(palette: theme.filesPanel, metrics: metrics, listSideInset: 0)
  }
}
