import Foundation
import MultishellCore

/// The `multishell` command: drives its own build's app, reports a session's
/// state, installs the agent hooks. Silent from a hook, loud from a terminal.
enum Helper {
  private static let helpFlags: Set<String> = ["--help", "-h"]
  static let helpCommands = helpFlags.union(["help"])
  /// Where a help flag is a subcommand's and never an option's value: `tabs -h`, `tabs open -h`.
  private static let subcommandWords = 2
  /// What hooks run, whose words are data: `--command -h` names a command.
  private static let reportCommands: Set<String> = [
    stateName, commandStartedName, commandFinishedName, relayName, AgentHookCatalogue.subcommand,
    AgentHookCatalogue.retiredSubcommand,
  ]

  static func run(
    _ arguments: [String],
    environment: [String: String],
    standardInput: FileHandle,
  )
    -> Int32
  {
    if let command = arguments.first, asksForHelp(arguments, within: subcommandWords) {
      return printHelp(on: command, environment: environment)
    }
    do {
      if let status = try runControl(arguments, environment: environment) { return status }
      switch arguments.first {
      case stateName:
        return try runState(arguments.dropFirst(), environment: environment)

      case commandStartedName:
        try runCommandStarted(arguments.dropFirst(), environment: environment)
        return 0

      case commandFinishedName:
        try runCommandFinished(arguments.dropFirst(), environment: environment)
        return 0

      case relayName:
        try runRelay(arguments.dropFirst(), environment: environment, input: standardInput)
        return 0

      // The retired line names no agent, so it reports nothing and exits 0.
      case AgentHookCatalogue.subcommand, AgentHookCatalogue.retiredSubcommand:
        reportAgentHook(
          agentID(in: arguments),
          event: hookEventName(in: arguments),
          environment: environment,
          input: standardInput,
        )
        return 0

      case installHooksName:
        try installAgentHooks(arguments.dropFirst())
        return 0

      case removeHooksName:
        try removeAgentHooks(arguments.dropFirst())
        return 0

      case "--version", "version":
        return try printVersion(arguments.dropFirst())

      case let command? where helpCommands.contains(command):
        return printHelp(on: arguments.dropFirst().first, environment: environment)

      case nil:
        let style = TextStyle(writingTo: STDERR_FILENO, environment: environment)
        FileHandle.standardError.write(Data(overview(style: style).utf8))
        return 2

      default:
        throw UsageError("unknown command \(arguments[0])")
      }
    } catch let error as UsageError {
      return printUsageError(error, for: arguments, environment: environment)
    } catch {
      printError("\(error)")
      return 1
    }
  }

  /// Later in the line a help flag may be an option's value, so only a line
  /// that fails to parse is taken as asking for help.
  private static func printUsageError(
    _ error: UsageError,
    for arguments: [String],
    environment: [String: String],
  ) -> Int32 {
    if let command = arguments.first, asksForHelp(arguments) {
      return printHelp(on: command, environment: environment)
    }
    guard let topic = error.topic, let text = usage(of: topic) else {
      printError("\(error.message)\n\nRun `multishell help` for the commands.")
      return 2
    }
    let style = TextStyle(writingTo: STDERR_FILENO, environment: environment)
    let synopsis = ([style.bold("Usage")] + CommandHelp(text).synopsis).joined(separator: "\n")
    printError(
      "\(error.message)\n\n\(synopsis)\n\nRun `multishell help \(topic)` for the details."
    )
    return 2
  }

  /// A help flag in the first `words` after the command, or anywhere before
  /// `--`, after which the words are text.
  private static func asksForHelp(_ arguments: [String], within words: Int = .max) -> Bool {
    guard let command = arguments.first, !helpCommands.contains(command),
      !reportCommands.contains(command)
    else { return false }
    return arguments.dropFirst().prefix(words).prefix { $0 != "--" }
      .contains(where: helpFlags.contains)
  }

  // `nil` for a command that does not drive the app; one branch a command group.
  // swiftlint:disable:next cyclomatic_complexity
  private static func runControl(
    _ arguments: [String],
    environment: [String: String],
  ) throws
    -> Int32?
  {
    guard let word = arguments.first, let command = ControlCommand(rawValue: word) else {
      return nil
    }
    let rest = arguments.dropFirst()
    switch command {
    case .actions: return try runActions(rest, environment: environment)
    case .open: return try runOpen(rest, environment: environment)
    case .quit: return try runQuit(rest, environment: environment)
    case .info: return try runInfo(rest, environment: environment)
    case .config: return try runConfig(rest, environment: environment)
    case .projects: return try runProjects(rest, environment: environment)
    case .worktrees: return try runWorktrees(rest, environment: environment)
    case .tabs: return try runTabs(rest, environment: environment)
    case .files: return try runFiles(rest, environment: environment)
    case .review: return try runReview(rest, environment: environment)
    case .pullRequest: return try runPullRequest(rest, environment: environment)
    case .ciRuns: return try runCI(rest, environment: environment)
    case .panes: return try runPanes(rest, environment: environment)
    case .userInterface: return try runUI(rest, environment: environment)
    case .board: return try runBoard(rest, environment: environment)
    case .sidebar: return try runSidebar(rest, environment: environment)
    case .window: return try runWindow(rest, environment: environment)
    case .debug: return try runDebug(rest, environment: environment)
    }
  }

  /// Asked for, so to standard output: it pipes into a pager.
  private static func printHelp(on topic: String?, environment: [String: String]) -> Int32 {
    let style = TextStyle(writingTo: STDOUT_FILENO, environment: environment)
    guard let text = help(on: topic, style: style) else {
      printError("no command \(topic ?? ""); `multishell help` lists them")
      return 2
    }
    print(text, terminator: "")
    return 0
  }

  private static func printVersion(_ arguments: ArraySlice<String>) throws -> Int32 {
    guard arguments.isEmpty else {
      throw UsageError("--version takes no arguments", topic: "version")
    }
    try printJSON([
      "controlProtocolVersion": ControlRequest.protocolVersion,
      "protocolVersion": SessionStateReport.protocolVersion,
    ])
    return 0
  }

  static func printError(_ message: String) {
    FileHandle.standardError.write(Data("multishell: \(message)\n".utf8))
  }
}
