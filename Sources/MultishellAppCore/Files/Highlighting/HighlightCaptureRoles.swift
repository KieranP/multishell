/// A grammar's capture names put into roles, by first component but for the
/// exceptions, some of which vary by grammar: `constructor` is Swift's `init`.
public enum HighlightCaptureRoles {
  /// Marks that colour nothing: a spell checker's, and a parse error, whose plain span would
  /// clear the colours of everything inside it.
  private static let notHighlights: Set<String> = ["error", "spell"]

  /// Names whose first component misleads: `variable.builtin` is `self`, `text.title` a
  /// heading, `character.special` Swift's `_`, `type.qualifier` Svelte's `{@const}` and SQL's `LOCAL`.
  private static let exceptions: [String: HighlightRole] = [
    "character.special": .plain, "variable.builtin": .keyword, "text.title": .keyword,
    "type.qualifier": .keyword,
    "text.uri": .string, "constructor": .type,
    "text.literal": .string, "text.reference": .function, "string.special.key": .plain,
    "diff.plus": .added, "diff.minus": .removed, "diff.delta": .changed,
  ]

  /// Read first: HTML's and Svelte's `constant` is the doctype, Fish's and Dockerfile's a
  /// variable; CSS's `property` a property or selector name, and XML's an attribute name.
  private static let exceptionsByLanguage: [HighlightLanguage: [String: HighlightRole]] = [
    .swift: ["constructor": .keyword],
    .html: ["constant": .keyword], .svelte: ["constant": .keyword],
    .css: ["property": .attribute], .scss: ["property": .attribute],
    .xml: ["property": .attribute, "markup.link": .string], .fish: ["constant": .plain],
    .dockerfile: ["constant": .plain],
  ]

  /// Kotlin's, SQL's and Make's queries still use the older names:
  /// `conditional`, `repeat` and the like for a keyword, `float` for a number.
  private static let byFirstComponent: [String: HighlightRole] = [
    "attribute": .attribute, "boolean": .number, "character": .string, "comment": .comment,
    "conditional": .keyword, "constant": .number, "delimiter": .punctuation,
    "escape": .string, "exception": .keyword, "float": .number, "function": .function,
    "import": .keyword, "include": .keyword, "keyword": .keyword, "module": .type,
    "namespace": .type, "number": .number, "punctuation": .punctuation, "repeat": .keyword,
    "storageclass": .keyword, "string": .string, "tag": .keyword, "type": .type,
  ]

  /// Code inside a string's interpolation: a hole in the string's colour, not a colour.
  public static func marksEmbeddedCode(_ name: String) -> Bool {
    name == "embedded" || name == "none"
  }

  /// `.plain` for `variable`, `operator`, `label` and the like, which still
  /// override an earlier pattern; `nil` for a mark that is no highlight.
  public static func role(
    forCapture name: String,
    in language: HighlightLanguage,
  ) -> HighlightRole? {
    // A name starting `_` only feeds a predicate, tree-sitter's convention.
    guard !notHighlights.contains(name), !name.hasPrefix("_"), !marksEmbeddedCode(name) else {
      return nil
    }
    if let exception = exceptionsByLanguage[language]?[name] ?? exceptions[name] {
      return exception
    }
    let first = name.split(separator: ".").first.map(String.init) ?? name
    return byFirstComponent[first] ?? .plain
  }
}
