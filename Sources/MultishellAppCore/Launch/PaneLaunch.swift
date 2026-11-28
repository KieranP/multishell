/// What a tab or pane the command line opens runs: a command, an agent on its
/// task, or, with all of them `nil`, the worktree's shell.
struct PaneLaunch {
  var title: String?
  var command: [String]?
  var agentID: String?
  var task: String?
}
