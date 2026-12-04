/// What a highlighted range is, which the theme's `file` section colours.
public enum HighlightRole: CaseIterable, Hashable, Sendable {
  /// A diff's added line, coloured as a file tab marks one.
  case added
  case attribute
  /// A context diff's `!` line, coloured as the git badge marks a changed file.
  case changed
  case comment
  case function
  case keyword
  /// A number, a boolean or a built-in constant.
  case number
  case plain
  case punctuation
  case removed
  case string
  case type
}
