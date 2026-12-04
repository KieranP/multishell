import MultishellAppCore
import MultishellCore
import MultishellGitKit
import SwiftUI

/// The panel's Search page: the field and its toggles, the paths, the files and
/// their matching lines, and the count; see Docs/design/files/project-search.md.
struct SearchPanelPage: View {
  let model: AppModel
  let worktree: Worktree
  let theme: Theme

  var body: some View {
    let state = model.textSearchState(of: worktree.id)
    VStack(spacing: 6) {
      SearchPageField(model: model, worktreeID: worktree.id, theme: theme)
      if let failure = model.textSearchFailure(of: worktree.id) {
        Text(failure)
          .font(model.metrics.font(size: model.metrics.caption))
          .foregroundStyle(theme.color(for: .deleted))
          .frame(maxWidth: .infinity, alignment: .leading)
          .fixedSize(horizontal: false, vertical: true)
          .textSelection(.enabled)
      }
      SearchPagePathsField(model: model, worktreeID: worktree.id, theme: theme)
    }
    .padding(.horizontal, UIMetrics.filesPanelListSideInset)
    .padding(.top, UIMetrics.filesPanelFieldTopInset)
    .padding(.bottom, UIMetrics.filesPanelFieldBottomInset)
    if let empty = model.textSearchEmptyText(of: worktree.id) {
      PanelPageEmptyState(
        text: empty,
        palette: theme.filesPanel,
        metrics: model.metrics,
        glyph: MagnifyingGlassShape(),
      ) {
        EmptyView()
      }
    } else {
      SearchPageRows(model: model, worktreeID: worktree.id, theme: theme)
    }
    PanelFooter(
      text: model.textSearchFooter(of: worktree.id) ?? "",
      palette: theme.filesPanel,
      metrics: model.metrics,
    ) {
      if state.isSearching {
        ProgressView().controlSize(.mini)
      }
    }
  }
}
