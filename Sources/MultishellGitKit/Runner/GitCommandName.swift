import MultishellCore

/// A git run as `git`, its subcommand and flags, without global options or flag
/// values, so two reads of different branches count as one command.
enum GitCommandName {
  /// Global options whose value is the next argument rather than after `=`.
  private static let globalOptionsTakingAValue: Set<String> = [
    "-C", "-c", "--git-dir", "--work-tree", "--namespace", "--exec-path",
  ]

  /// Subcommands whose next word is the action they take, `worktree remove`.
  private static let subcommandsWithActions: Set<String> = [
    "worktree", "remote", "stash", "submodule", "notes", "sparse-checkout", "bisect",
  ]

  /// A subcommand's options whose value is the next argument; grep's pattern may
  /// start with `-`, and is the user's text besides.
  private static let subcommandOptionsTakingAValue: [String: Set<String>] = ["grep": ["-e"]]

  private static let program = "git"

  static func of(_ arguments: [String]) -> String {
    var rest = arguments[...]
    while let first = rest.first, first.hasPrefix("-") {
      rest = rest.dropFirst(globalOptionsTakingAValue.contains(first) ? 2 : 1)
    }
    guard let subcommand = rest.popFirst() else { return program }
    var words = [program, subcommand]
    if subcommandsWithActions.contains(subcommand), let action = rest.first,
      !action.hasPrefix("-")
    {
      words.append(action)
      rest = rest.dropFirst()
    }
    let takingAValue = subcommandOptionsTakingAValue[subcommand] ?? []
    var options = rest.prefix { $0 != "--" }
    var flags: [String] = []
    while let option = options.popFirst() {
      guard option.hasPrefix("-") else { continue }
      flags.append(String(option.prefix { $0 != "=" }))
      if takingAValue.contains(option) { options = options.dropFirst() }
    }
    return (words + flags.uniqued(by: \.self)).joined(separator: " ")
  }
}
