import Foundation

@testable import MultishellCore

extension WorktreePlaceholder {
  static let sampleProject = Project(folder: URL(fileURLWithPath: "/Users/dev/Work/multishell"))

  /// A worktree of `sampleProject` on `kieran/fix`, which the sidebar calls "The fix", its
  /// block starting at 3040.
  static var sampleValues: [WorktreePlaceholder: String] {
    values(
      project: sampleProject,
      worktree: Worktree(
        folder: URL(fileURLWithPath: "/Users/dev/Work/multishell-worktrees/fix"),
        projectID: sampleProject.id,
        head: "abc1234",
        branch: "kieran/fix",
      ),
      worktreeName: "The fix",
      port: 3040,
    )
  }

  /// A worktree of `sampleProject` on `branch`, named for it.
  static func sampleValues(branch: String) -> [WorktreePlaceholder: String] {
    values(
      project: sampleProject,
      worktree: Worktree(
        folder: URL(fileURLWithPath: "/Users/dev/Work/multishell-worktrees/w"),
        projectID: sampleProject.id,
        head: "abc1234",
        branch: branch,
      ),
      worktreeName: branch,
      port: 3040,
    )
  }
}
