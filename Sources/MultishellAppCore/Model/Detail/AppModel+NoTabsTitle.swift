import MultishellCore

extension AppModel {
  /// The no-tabs placeholder's title, its worktree's name kept on one line where
  /// the title wraps; see Docs/design/worktrees/sidebar.md.
  public func noTabsTitle(of worktree: Worktree) -> String {
    t("empty.no-terminals", displayName(of: worktree).unbrokenAtSlashesAndHyphens)
  }
}
