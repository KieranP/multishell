import MultishellAppCore

/// Patterns of ours read after a language's own queries: restatements of ones a later general
/// pattern overrides, and tokens a shipped query misses.
enum HighlightQueryCorrections {
  private static let customProperties = """
    ((property_name) @variable (#match? @variable "^--"))
    ((plain_value) @variable (#match? @variable "^--"))
    """

  private static let scssNames = """
    (mixin_statement name: (identifier) @function)
    (function_statement name: (identifier) @function)
    """

  // The grammar lexes `{:else if}` as one token, which the shipped `"else"` and `"if"` miss.
  private static let svelteElseIf = "\"else if\" @keyword"

  // The shipped query colours a line's `+` or `-` as punctuation after colouring the line.
  private static let diffSigns = """
    (addition ["+" "++" "+++" "++++" ">"] @diff.plus)
    (deletion ["-" "--" "---" "----" "<"] @diff.minus)
    (change "!" @diff.delta)
    (old_file "---" @diff.minus)
    (new_file "+++" @diff.plus)
    """

  // The grammar names a setting's value but its query leaves it plain.
  private static let iniValues = "(setting_value) @string"

  // The shipped query colours an unquoted key as a constant; JSON colours every key as a string.
  private static let json5Keys = "(member name: (identifier) @string)"

  private static let queries: [HighlightLanguage: String] = [
    .css: customProperties, .scss: customProperties + "\n" + scssNames, .svelte: svelteElseIf,
    .diff: diffSigns, .ini: iniValues, .json5: json5Keys,
  ]

  static func query(for language: HighlightLanguage) -> String? {
    queries[language]
  }
}
