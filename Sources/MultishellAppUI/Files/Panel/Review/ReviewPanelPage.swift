import MultishellAppCore
import MultishellCore
import SwiftUI

/// The worktree's review comments by file, and Send at the foot; see
/// Docs/design/files/review-comments.md.
struct ReviewPanelPage: View {
  let model: AppModel
  let worktree: Worktree
  let theme: Theme

  var body: some View {
    let page = model.reviewPage(of: worktree.id)
    let metrics = model.metrics
    VStack(spacing: 0) {
      if let text = page.emptyText {
        PanelPageEmptyState(
          text: text,
          palette: theme.filesPanel,
          metrics: metrics,
          glyph: SpeechBubbleShape(),
        ) {
          EmptyView()
        }
      } else {
        ScrollView {
          LazyVStack(alignment: .leading, spacing: 8) {
            if page.showsClearSent {
              clearSentButton(metrics: metrics)
            }
            ForEach(page.groups) { group in
              ReviewFileGroupView(
                model: model,
                worktreeID: worktree.id,
                group: group,
                theme: theme,
              )
            }
          }
          .padding(.vertical, 4)
        }
      }
      ReviewSendFooter(model: model, worktree: worktree, theme: theme)
    }
  }

  /// Over the list's top right, the page having no heading of its own: the other pages have none.
  private func clearSentButton(metrics: UIMetrics) -> some View {
    Button(t("review.clear-sent")) { model.clearSentReviewComments(in: worktree.id) }
      .buttonStyle(.plain)
      .font(metrics.font(size: metrics.caption))
      .foregroundStyle(theme.filesPanel.textSecondary)
      .frame(maxWidth: .infinity, alignment: .trailing)
      .padding(.horizontal, UIMetrics.panelSideInset)
  }
}
