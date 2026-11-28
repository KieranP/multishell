import Foundation
import MultishellCore

extension Helper {
  static func runPanes(
    _ arguments: ArraySlice<String>,
    environment: [String: String],
  ) throws
    -> Int32
  {
    let topic = ControlCommand.panes.rawValue
    if arguments.first == "split" {
      let order = try splitOrder(arguments.dropFirst(), environment: environment)
      return try ask(.splitPane(order), environment: environment)
    }
    let (words, optionWords) = positionals(arguments.dropFirst())
    switch (arguments.first, words.count) {
    case ("select", 1):
      try noOptions(optionWords, topic: topic)
      return try ask(
        .selectPane(id: try tabOrPaneID(words[0], topic: topic)),
        environment: environment,
      )

    case ("close", 1):
      let force = try isForced(optionWords, topic: topic)
      return try ask(
        .closePane(id: try tabOrPaneID(words[0], topic: topic), force: force),
        environment: environment,
      )

    case ("show", 1):
      try noOptions(optionWords, topic: topic)
      return try ask(
        .describePane(id: try tabOrPaneID(words[0], topic: topic)),
        environment: environment,
      )

    case ("clear-status", 1):
      try noOptions(optionWords, topic: topic)
      return try ask(
        .clearPaneState(id: try tabOrPaneID(words[0], topic: topic)),
        environment: environment,
      )

    default:
      let status = try runPaneTerminal(
        arguments.first,
        words,
        optionWords,
        environment: environment,
      )
      guard let status else {
        throw UsageError(
          "panes needs: split, select, close, type, paste, key, show, read, wait, find "
            + "or clear-status",
          topic: topic,
        )
      }
      return status
    }
  }

  /// `--tab`'s split, else the calling pane's, else the one in view.
  private static func splitOrder(
    _ arguments: ArraySlice<String>,
    environment: [String: String],
  ) throws -> SplitPaneOrder {
    let topic = ControlCommand.panes.rawValue
    let (head, tail) = splitAtDoubleDash(arguments)
    let (words, optionWords) = positionals(head)
    guard words.isEmpty else {
      throw UsageError("panes split takes no words; a command goes after --", topic: topic)
    }
    let options = try CommandOptions(
      optionWords,
      valued: ["tab", "agent", "prompt"],
      flags: ["down"],
      topic: topic,
    )
    let command = try commandToRun(tail, besides: options, topic: topic)
    let named = try options["tab"].map { try tabOrPaneID($0, topic: topic) }
    let calling = named == nil ? try callingPane(environment: environment) : nil
    return SplitPaneOrder(
      axis: options.has("down") ? .vertical : .horizontal,
      tabID: named,
      paneID: calling?.paneID,
      agentID: options["agent"],
      task: options["prompt"],
      command: command,
    )
  }
}
