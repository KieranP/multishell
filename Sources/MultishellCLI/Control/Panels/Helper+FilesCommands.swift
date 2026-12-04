import MultishellCore

extension Helper {
  static func runFiles(
    _ arguments: ArraySlice<String>,
    environment: [String: String],
  ) throws
    -> Int32
  {
    let topic = ControlCommand.files.rawValue
    let (words, optionWords) = positionals(arguments.dropFirst())
    if arguments.first == "search" {
      guard words.count == 1, !words[0].isEmpty else {
        throw UsageError(
          "files search needs TEXT, then --case, --word, --regex or --paths SPECS",
          topic: topic,
        )
      }
      let request = ControlRequest.searchFiles(
        try searchQuery(words[0], optionWords, topic: topic)
      )
      return try ask(request, environment: environment, timeout: nil)
    }
    try noOptions(optionWords, topic: topic)
    switch (arguments.first, words.count) {
    case ("list", 0): return try ask(.listFiles, environment: environment)

    case ("filter", 0...1):
      return try ask(.filterFiles(text: words.first ?? ""), environment: environment)

    case ("expand", 1), ("collapse", 1):
      let request = ControlRequest.setFilesFolderExpanded(
        path: words[0],
        expanded: arguments.first == "expand",
      )
      return try ask(request, environment: environment)

    default:
      throw UsageError(
        "files needs: list, filter [TEXT], expand PATH, collapse PATH or search TEXT",
        topic: topic,
      )
    }
  }

  private static func searchQuery(
    _ text: String,
    _ optionWords: ArraySlice<String>,
    topic: String,
  ) throws -> TextSearchQuery {
    let options = try CommandOptions(
      optionWords,
      valued: ["paths"],
      flags: ["case", "word", "regex"],
      topic: topic,
    )
    return TextSearchQuery(
      text: text,
      matchesCase: options.has("case"),
      matchesWholeWord: options.has("word"),
      isRegularExpression: options.has("regex"),
      paths: options["paths"] ?? "",
    )
  }
}
