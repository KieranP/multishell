import Foundation

/// The pane a command runs in and where it sits now, asked of the app rather
/// than read from the environment, which a tab moved to another worktree keeps.
struct CallingPane {
  let paneID: UUID
  let worktree: String
}
