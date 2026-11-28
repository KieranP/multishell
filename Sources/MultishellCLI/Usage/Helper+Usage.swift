import Foundation
import MultishellCore

extension Helper {
  /// The commands each usage text covers, its help titled by them all.
  private static let topicTexts: [(words: [String], text: String)] =
    [
      (["--version"], versionUsage),
      ([stateName], stateUsage),
      ([commandStartedName, commandFinishedName, relayName], shellReportUsage),
      ([AgentHookCatalogue.subcommand, installHooksName, removeHooksName], agentHookUsage),
    ] + ControlCommand.allCases.map { ([$0.rawValue], usage(of: $0)) }

  private static let topicAliases = ["version": "--version"]

  private static let usageByTopic: [String: String] = Dictionary(
    keepingFirst: topicTexts.flatMap { words, text in words.map { ($0, text) } }
  )

  /// One command's usage text, or `nil` for a word that is not a command.
  static func usage(of topic: String) -> String? {
    usageByTopic[topicAliases[topic] ?? topic]
  }

  /// The overview where no topic or `help` is asked for; `nil` for a word
  /// that is neither a command nor the environment.
  static func help(on topic: String?, style: TextStyle) -> String? {
    guard let topic, !helpCommands.contains(topic) else { return overview(style: style) }
    if topic == environmentTopic { return environmentHelp(style: style) }
    guard let text = usage(of: topic) else { return nil }
    let covered = topicTexts.filter { $0.text == text }.flatMap(\.words).sorted { first, second in
      firstForm(of: first, in: text) < firstForm(of: second, in: text)
    }
    // A text covering several commands has no one summary.
    let summary =
      covered.count == 1
      ? overviewGroups.flatMap(\.entries).first { $0.name == covered[0] }?.summary : nil
    let title = "multishell " + covered.joined(separator: ", ")
    return CommandHelp(text).rendered(title: title, summary: summary, style: style)
  }

  /// Where `command`'s first form starts, so a shared text's title follows its order.
  private static func firstForm(of command: String, in text: String) -> String.Index {
    text.range(of: "usage: multishell \(command)")?.lowerBound ?? text.endIndex
  }

  // One case a command, exhaustive, as `runControl` is.
  // swiftlint:disable:next cyclomatic_complexity
  private static func usage(of command: ControlCommand) -> String {
    switch command {
    case .actions: actionsUsage
    case .info, .open, .quit: appUsage
    case .board: boardUsage
    case .ciRuns: ciUsage
    case .config: configUsage
    case .debug: debugUsage
    case .files: filesUsage
    case .panes: paneUsage
    case .projects: projectUsage
    case .pullRequest: pullRequestUsage
    case .review: reviewUsage
    case .sidebar: sidebarUsage
    case .tabs: tabUsage
    case .userInterface: uiUsage
    case .window: windowUsage
    case .worktrees: worktreeUsage
    }
  }
}
