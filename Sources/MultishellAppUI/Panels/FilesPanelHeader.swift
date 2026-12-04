import MultishellAppCore
import MultishellCore
import MultishellServices
import SwiftUI

/// The panel's Files, Search, Changes, Review, PR and CI, and the glyph that shuts it, in the
/// title bar's band; see Docs/design/files/panel.md.
struct FilesPanelHeader: View {
  let model: AppModel
  let theme: Theme

  var body: some View {
    HStack(spacing: 0) {
      HStack(spacing: 2) {
        FilesPanelModeTab(model: model, mode: .files, name: t("files-panel.files"), theme: theme) {
          HeaderShapeGlyph(shape: FileTreeShape())
        }
        FilesPanelModeTab(model: model, mode: .search, name: t("files-panel.search"), theme: theme)
        {
          HeaderShapeGlyph(shape: MagnifyingGlassShape())
        }
        FilesPanelModeTab(
          model: model,
          mode: .changes,
          name: t("files-panel.changes"),
          theme: theme,
        ) {
          HeaderShapeGlyph(shape: ChangedDocumentShape())
        }
        FilesPanelModeTab(
          model: model,
          mode: .review,
          name: t("files-panel.review"),
          theme: theme,
          waiting: model.showsReviewDot ? t("review.comments-waiting") : nil,
        ) {
          HeaderShapeGlyph(shape: SpeechBubbleShape())
        }
        if model.showsPullRequestPanelPage {
          FilesPanelModeTab(
            model: model,
            mode: .pullRequest,
            name: t("files-panel.pull-request"),
            theme: theme,
          ) {
            HeaderShapeGlyph(shape: PullRequestShape(shape: .open))
          }
        }
        if model.showsCIPanelPage {
          FilesPanelModeTab(model: model, mode: .ciRuns, name: t("files-panel.ci"), theme: theme) {
            HeaderShapeGlyph(shape: CIRunShape(status: .passed))
          }
        }
      }
      .accessibilityElement(children: .contain)
      .accessibilityLabel(t("files-panel.which"))
      Spacer(minLength: 8)
      FilesPanelToggle(model: model, theme: theme)
    }
    .windowHeader(fill: theme.header.background)
    .hairline(.bottom, theme.header)
    // Its tabs' tooltips hang over the page under it.
    .zIndex(1)
  }
}
