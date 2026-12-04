import Foundation
import MultishellCore

extension Helper {
  /// The words before the first option, then any after `--`, which ends the
  /// options so a word may start with a dash; a lone `-` is a word, as in POSIX.
  static func positionals(
    _ arguments: ArraySlice<String>
  ) -> (words: [String], optionWords: ArraySlice<String>) {
    let end = arguments.firstIndex(of: "--")
    let head = arguments[..<(end ?? arguments.endIndex)]
    // A negative number is a word, a share or a count, as no option is named for one.
    let firstOption =
      head.firstIndex { $0.hasPrefix("-") && $0 != "-" && Double($0) == nil } ?? head.endIndex
    let afterEnd = end.map { arguments[($0 + 1)...] } ?? []
    return (Array(head[..<firstOption]) + afterEnd, head[firstOption...])
  }

  /// Relative to where this runs, as a shell user means it: a project's folder,
  /// the file a screenshot is written to, or the one a stand-in is read from.
  static func absolutePath(_ path: String?) -> String {
    let here = URL(fileURLWithPath: FileManager.default.currentDirectoryPath, isDirectory: true)
    return URL(fileURLWithPath: path ?? ".", isDirectory: true, relativeTo: here)
      .standardizedFileURL.path
  }

  static func noOptions(_ optionWords: ArraySlice<String>, topic: String) throws {
    _ = try CommandOptions(optionWords, valued: [], topic: topic)
  }

  /// Whether `--force` is the one option given.
  static func isForced(_ optionWords: ArraySlice<String>, topic: String) throws -> Bool {
    try CommandOptions(optionWords, valued: [], flags: ["force"], topic: topic).has("force")
  }

  /// A tab's or pane's id, as `tabs list` prints them.
  static func tabOrPaneID(_ text: String, topic: String) throws -> UUID {
    guard let id = UUID(uuidString: text) else {
      throw UsageError("not an id: \(text); `multishell tabs list` names them", topic: topic)
    }
    return id
  }

  static func projectID(_ text: String, topic: String) throws -> String {
    guard ControlID.isProject(text) else {
      throw UsageError(
        "not a project id: \(text); `multishell projects list` names them",
        topic: topic,
      )
    }
    return text
  }

  static func worktreeID(_ text: String, topic: String) throws -> String {
    guard ControlID.isWorktree(text) else {
      throw UsageError(
        "not a worktree id: \(text); `multishell worktrees list` names them",
        topic: topic,
      )
    }
    return text
  }

  /// A Send's `--to`; `nil` where none is given, which the app takes for the
  /// agent the page's picker shows.
  static func recipientOption(in options: CommandOptions, topic: String) throws -> UUID? {
    try options["to"].map { try tabOrPaneID($0, topic: topic) }
  }

  /// What comes before `--` and the command after it, `nil` where there is no `--`.
  static func splitAtDoubleDash(
    _ arguments: ArraySlice<String>
  ) -> (head: ArraySlice<String>, command: ArraySlice<String>?) {
    guard let marker = arguments.firstIndex(of: "--") else { return (arguments, nil) }
    return (arguments[..<marker], arguments[(marker + 1)...])
  }

  /// The command after `--` that a new tab or pane runs, refused where it is
  /// empty or `--agent` or `--prompt` asks for an agent as well.
  static func commandToRun(
    _ command: ArraySlice<String>?,
    besides options: CommandOptions,
    topic: String,
  ) throws -> [String]? {
    guard let command else { return nil }
    guard !command.isEmpty else { throw UsageError("-- needs a command after it", topic: topic) }
    guard options["agent"] == nil, options["prompt"] == nil else {
      throw UsageError("give an agent or a command after --, not both", topic: topic)
    }
    return Array(command)
  }

  /// A rename's second word; none, or an empty one, hands the name back.
  static func givenName(in words: [String]) -> String? {
    words.count == 2 && !words[1].isEmpty ? words[1] : nil
  }

  /// A divider's shares, relative, as `tabs show` prints them: numbers above zero
  /// whose sum a number can hold, the store's own rule.
  static func shares(_ words: some Collection<String>, topic: String) throws -> [Double] {
    let shares = try words.map { word in
      guard let share = Double(word) else {
        throw UsageError("a share is a number above zero, not \(word)", topic: topic)
      }
      return share
    }
    guard LayoutWeight.allUsable(shares) else {
      throw UsageError("shares are numbers above zero, and not so large", topic: topic)
    }
    return shares
  }

  /// `1,0`: each split's child, from the root down, as `tabs show` nests them.
  static func splitPath(_ text: String, topic: String) throws -> [Int] {
    try text.split(separator: ",", omittingEmptySubsequences: false).map { step in
      guard let index = Int(step), index >= 0 else {
        throw UsageError("--at takes child indices such as 1,0, not \(text)", topic: topic)
      }
      return index
    }
  }
}
