import MultishellAppCore
import MultishellCore
import SwiftUI

/// Project › name, a renamed one's branch, the path, the play button, the worktree menu
/// and, panel shut, the Files toggle. The path gives way first; the names never do.
struct WorktreeHeader: View {
  /// A renamed worktree's branch gives way after the path and before the names.
  private static let branchPriority = WorktreeBreadcrumb.headerNamePriority / 2

  let model: AppModel
  let worktree: Worktree
  let theme: Theme

  var body: some View {
    let project = model.workspace.project(worktree.projectID)
    let hasCustomName = model.customName(of: worktree) != nil
    HStack(spacing: 6) {
      if let project {
        ProjectIconView(
          settings: model.effectiveSettings(for: project),
          isMissing: model.missingProjects.contains(project.id),
          theme: theme,
          palette: theme.header,
          size: model.metrics.glyph,
        )
      }
      WorktreeBreadcrumb(
        projectName: project?.name ?? "",
        worktreeName: model.displayName(of: worktree),
        hasCustomName: hasCustomName,
        style: .header,
        theme: theme,
        metrics: model.metrics,
      )
      // A renamed worktree still says which branch it is: every git command
      // the user runs here acts on that, not on the name they chose.
      if hasCustomName {
        BranchNameText(
          name: worktree.name,
          font: .system(size: model.metrics.caption, design: .monospaced),
          color: theme.header.textTertiary,
          prefixColor: theme.header.textTertiary,
        )
        .layoutPriority(Self.branchPriority)
      }
      TruncatedOrHiddenText(
        worktree.folder.path.abbreviatingHomeDirectory(),
        floor: UIMetrics.truncatedPathFloor(atSize: model.metrics.caption),
        insets: EdgeInsets(top: 0, leading: 6, bottom: 0, trailing: 0),
      )
      .truncationMode(.head)
      .font(.system(size: model.metrics.caption, design: .monospaced))
      .foregroundStyle(theme.header.textTertiary)
      Spacer(minLength: 8)
      ActionsPlayMenu(model: model, worktree: worktree, theme: theme)
      worktreeMenu
      if model.worktreeHeaderShowsFilesPanelToggle {
        FilesPanelToggle(model: model, theme: theme)
      }
    }
    .windowHeader(fill: theme.header.background)
  }

  /// Everything that acts on the selected worktree, in one place a new user
  /// can find; the sidebar's context menu has the same items.
  private var worktreeMenu: some View {
    HeaderActionsMenu(help: t("action.worktree-actions"), palette: theme.header) {
      WorktreeActions(model: model, worktree: worktree)
    }
  }
}
