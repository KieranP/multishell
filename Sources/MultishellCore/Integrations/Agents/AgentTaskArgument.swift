/// How an agent is handed the task it starts on, after its flags. Each case
/// keeps a task opening with a dash from being read as a flag.
public enum AgentTaskArgument: Hashable, Sendable {
  /// The prompt operand, behind `--`.
  case operand
  /// An option taking the task as its value, joined by `=`.
  case option(String)

  /// Claude's CLI reads a lone word behind `--` as a subcommand, so
  /// `claude -- doctor` runs doctor; no subcommand name ends in a space.
  private static func unlikeAnySubcommand(_ line: String) -> String {
    line.contains(where: \.isWhitespace) ? line : line + " "
  }

  public func arguments(for task: String) -> [String] {
    arguments(forPrompt: task.joinedOntoOneLine)
  }

  /// Line breaks kept, for a CLI run directly rather than through a shell.
  func arguments(forPrompt prompt: String) -> [String] {
    switch self {
    case .operand: ["--", Self.unlikeAnySubcommand(prompt)]
    case .option(let name): ["\(name)=\(prompt)"]
    }
  }
}
