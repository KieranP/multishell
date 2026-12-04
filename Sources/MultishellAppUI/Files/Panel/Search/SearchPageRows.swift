import MultishellAppCore
import MultishellCore
import SwiftUI

/// The Search page's list, scrolled to keep the selected line in sight as Up
/// and Down move it.
struct SearchPageRows: View {
  let model: AppModel
  let worktreeID: Worktree.ID
  let theme: Theme

  var body: some View {
    let rows = model.textSearchRows(of: worktreeID)
    let selected = model.textSearchState(of: worktreeID).selectedHit
    let widestLineNumber = model.textSearchWidestLineNumber(of: worktreeID)
    ScrollViewReader { proxy in
      ScrollView {
        LazyVStack(spacing: 0) {
          ForEach(rows) { row in
            switch row {
            case .file(let file):
              SearchPageFileRow(model: model, worktreeID: worktreeID, row: file, theme: theme)

            case .hit(let hit):
              SearchPageHitRow(
                model: model,
                worktreeID: worktreeID,
                row: hit,
                widestLineNumber: widestLineNumber,
                theme: theme,
              )
            }
          }
        }
        .padding(.horizontal, UIMetrics.filesPanelListSideInset)
        .padding(.bottom, UIMetrics.filesPanelListBottomInset)
      }
      .onChange(of: selected) { _, selected in
        guard let selected else { return }
        proxy.scrollTo(TextSearchRowID.hit(selected))
      }
    }
  }
}
