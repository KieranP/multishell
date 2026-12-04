import MultishellCore
import MultishellGitKit

/// The Files panel footer's words: what changed, which the counts follow, then
/// what the panel left out, after them; see Docs/design/files/panel.md.
public enum FilesPanelFooterText {
  public static func changes(_ summary: FilesPanelSummary) -> String {
    switch summary.comparison {
    case .head:
      summary.changedFiles > 0
        ? t("files-panel.footer-changed", summary.changedFiles) : t("files-panel.no-changes")

    case .noBase:
      t("files-panel.no-base")

    case .unread:
      ""

    case .unreadable(let baseName):
      t("files-panel.branch-unreadable", baseName)

    case .branch(let changes) where changes.mergeBase == nil:
      t("files-panel.no-shared-history", changes.baseName)

    case .branch(let changes):
      summary.changedFiles > 0
        ? t("files-panel.footer-changed", summary.changedFiles)
        : t("files-panel.no-branch-changes", changes.baseName)
    }
  }

  /// `nil` where the panel lists everything.
  public static func omissions(_ summary: FilesPanelSummary) -> String? {
    var parts: [String] = []
    if summary.unlistedUntrackedFiles > 0 {
      parts.append(t("files-panel.unlisted-new", summary.unlistedUntrackedFiles))
    }
    if summary.isTrackedListCapped {
      parts.append(t("files-panel.tracked-capped", WorktreeGit.trackedPathLimit))
    }
    guard !parts.isEmpty else { return nil }
    let sentences = parts.joined(separator: " ")
    if case .unread = summary.comparison { return sentences }
    return t("files-panel.footer-part", sentences)
  }
}
