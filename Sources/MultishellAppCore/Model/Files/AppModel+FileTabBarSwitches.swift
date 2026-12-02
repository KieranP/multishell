import MultishellCore

/// The switches a file tab's bar offers; see Docs/design/files/file-tabs.md.
extension AppModel {
  public func fileTabBarSwitches(for tab: FileTab) -> FileTabBarSwitches {
    FileTabBarSwitches(
      offersChangeScope: offersChangeScopeSwitch(in: tab.worktreeID),
      offersLayout: offersLayoutSwitch(for: tab),
      offersRendering: offersRenderingSwitch(for: tab),
    )
  }
}
