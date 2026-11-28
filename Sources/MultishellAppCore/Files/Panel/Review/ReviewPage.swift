import MultishellCore

/// What the Files panel's Review page draws for one worktree, every decision
/// made here; see Docs/design/files/review-comments.md.
public struct ReviewPage: Equatable, Sendable {
  public let showsClearSent: Bool
  /// In path order.
  public let groups: [ReviewFileGroup]

  /// `nil` where there is a comment to list. The window's header already names the branch.
  public var emptyText: PanelPageEmptyText? {
    groups.isEmpty
      ? PanelPageEmptyText(title: t("review.empty"), detail: t("review.empty-hint")) : nil
  }

  init(
    comments: [ReviewComment],
    shownScope: ChangeScope,
    selected: ReviewComment.ID?,
  ) {
    showsClearSent = comments.contains { !$0.isPending }
    let byPath = Dictionary(grouping: comments, by: \.path)
    groups = byPath.keys.sorted().map { path in
      let fileComments = (byPath[path] ?? []).inReviewOrder
      let pending = fileComments.count(where: \.isPending)
      return ReviewFileGroup(
        path: path,
        fileName: path.lastSlashSeparatedPart,
        countText: Self.countText(pending: pending, of: fileComments.count),
        rows: fileComments.map { comment in
          ReviewRow(
            id: comment.id,
            lineLabel: comment.lineLabel,
            scopeNote: Self.scopeNote(of: comment, shownScope: shownScope),
            chip: ReviewChip(comment),
            text: comment.text,
            isSelected: comment.id == selected,
          )
        },
      )
    }
  }

  /// None for a file's one comment, whose chip already says whether it waits.
  private static func countText(pending: Int, of count: Int) -> String? {
    guard count > 1 else { return nil }
    return pending > 0 ? t("count.to-send", pending) : t("count.comments", count)
  }

  private static func scopeNote(of comment: ReviewComment, shownScope: ChangeScope) -> String? {
    guard comment.side == .committed, comment.scope != shownScope else { return nil }
    switch comment.scope {
    case .branch: return t("review.scope-branch")
    case .modified: return t("review.scope-modified")
    }
  }
}
