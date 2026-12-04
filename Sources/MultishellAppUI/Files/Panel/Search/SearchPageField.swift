import MultishellAppCore
import MultishellCore
import SwiftUI

/// The Search page's field, Match Case, Whole Word and Regular Expression at its
/// end; Up and Down walk the lines and Return opens the one selected.
struct SearchPageField: View {
  let model: AppModel
  let worktreeID: Worktree.ID
  let theme: Theme

  @FocusState private var isFocused: Bool

  var body: some View {
    let metrics = model.metrics
    let text = model.textSearchQueryBinding(\.text, of: worktreeID)
    HStack(spacing: 4) {
      FilesPanelGlassField(
        text: text,
        prompt: t("search-page.prompt"),
        clearHelp: t("search-page.clear"),
        theme: theme,
        metrics: metrics,
        isFocused: $isFocused,
        step: { model.stepTextSearchSelection($0, in: worktreeID) },
        submit: { Task { await model.openSelectedTextSearchHit(in: worktreeID) } },
      )
      SearchPageToggle(
        label: "Aa",
        help: t("search-page.match-case"),
        isOn: model.textSearchQueryBinding(\.matchesCase, of: worktreeID),
        theme: theme,
        metrics: metrics,
      )
      SearchPageToggle(
        label: "wd",
        help: t("search-page.whole-word"),
        isUnderlined: true,
        isOn: model.textSearchQueryBinding(\.matchesWholeWord, of: worktreeID),
        theme: theme,
        metrics: metrics,
      )
      SearchPageToggle(
        label: ".*",
        help: t("search-page.regular-expression"),
        isOn: model.textSearchQueryBinding(\.isRegularExpression, of: worktreeID),
        theme: theme,
        metrics: metrics,
      )
    }
    .filterWell(palette: theme.filesPanel, metrics: metrics, listSideInset: 0)
    // On appear too: Cmd+Shift+S asks before the page exists. A turn after, as
    // SwiftUI drops a focus write made while the field first appears.
    .onAppear { DispatchQueue.main.async(execute: claimField) }
    .onChange(of: model.textSearchFieldRequests.contains(worktreeID)) { claimField() }
  }

  private func claimField() {
    if model.takeTextSearchFieldRequest(worktreeID) { isFocused = true }
  }
}
