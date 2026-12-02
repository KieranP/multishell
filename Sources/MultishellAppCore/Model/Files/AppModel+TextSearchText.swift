import MultishellCore

/// What the Search page says over no rows, and its footer's count; see
/// Docs/design/files/project-search.md.
extension AppModel {
  /// `nil` where rows show, or git's refusal, which the page says under its field.
  public func textSearchEmptyText(of id: Worktree.ID) -> PanelPageEmptyText? {
    let state = textSearchState(of: id)
    guard !state.query.isEmpty else {
      let name = workspace.worktree(id).map(workspace.displayName(of:)) ?? ""
      return PanelPageEmptyText(
        title: t("text-search.prompt", name.unbrokenAtSlashesAndHyphens),
        detail: t("text-search.prompt-detail"),
      )
    }
    guard textSearchFailure(of: id) == nil, state.results?.files.isEmpty ?? true else {
      return nil
    }
    // A rerun keeps "No matches" until it lands, as it keeps a list.
    let isAwaitingAnswer = state.isSearching && state.results?.query != state.query
    return PanelPageEmptyText(
      title: isAwaitingAnswer ? t("text-search.searching") : t("text-search.no-matches"),
      detail: nil,
    )
  }

  /// git's refusal of the query in the field, none of one typed since.
  public func textSearchFailure(of id: Worktree.ID) -> String? {
    let state = textSearchState(of: id)
    guard let results = state.results, results.query == state.query else { return nil }
    return results.failure
  }

  /// The count found so far, said to stop at the limit; `nil` with nothing found.
  public func textSearchFooter(of id: Worktree.ID) -> String? {
    guard let results = textSearchState(of: id).results, !results.files.isEmpty else { return nil }
    let summary = t(
      "text-search.summary",
      t("text-search.match-count", results.matchCount),
      t("text-search.file-count", results.files.count),
    )
    return results.isCapped ? t("text-search.capped", summary) : summary
  }
}
