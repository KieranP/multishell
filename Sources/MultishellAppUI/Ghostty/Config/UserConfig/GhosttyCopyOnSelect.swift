import Foundation

/// On a Mac, `true` and an empty value pick a selection clipboard the app lacks
/// without naming it; `primary` or `both` is the user's own choice and passes on.
enum GhosttyCopyOnSelect {
  private static let key = "copy-on-select"
  private static let replacementForUnnamedSelectionClipboard = ["true": "clipboard", "": "none"]

  static func replacingUnnamedSelectionClipboard(in text: String) -> String {
    GhosttyConfigLine.lines(of: text).map { line in
      guard let setting = GhosttyConfigLine.setting(of: line), setting.key == key,
        let replacement = replacementForUnnamedSelectionClipboard[setting.value]
      else { return String(line) }
      return "\(key) = \(replacement)"
    }.joined(separator: "\n")
  }
}
