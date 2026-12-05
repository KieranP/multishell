import Foundation
import MultishellAppCore

/// How Ghostty reads one line of its config, the include walk and the
/// allow-list both splitting a file the same way.
enum GhosttyConfigLine {
  private static let blanks = CharacterSet(charactersIn: " \t")
  private static let lineEndBlanks = CharacterSet(charactersIn: " \t\r")

  /// Ghostty ends a line at `\n` or `\r\n` and nowhere else.
  static func lines(of text: String) -> [Substring] { text.lines() }

  /// What a line sets, before its first `=`, and empty for a line with none.
  static func key(of line: Substring) -> String {
    guard let separator = line.unicodeScalars.firstIndex(of: "=") else { return "" }
    return line[..<separator].trimmingCharacters(in: .whitespaces).lowercased()
  }

  /// The key as written and the value as Ghostty's line iterator hands them on:
  /// the line trimmed of spaces, tabs and CRs, then each side of spaces and tabs.
  static func setting(of line: Substring) -> (key: String, value: String)? {
    let trimmed = line.trimmingCharacters(in: lineEndBlanks)
    guard let separator = trimmed.unicodeScalars.firstIndex(of: "=") else { return nil }
    let key = trimmed[..<separator].trimmingCharacters(in: blanks)
    let value = trimmed[trimmed.unicodeScalars.index(after: separator)...]
    return (key, unquoted(value.trimmingCharacters(in: blanks)))
  }

  /// By byte: a combining mark after a quote joins it into one `Character`.
  static func unquoted(_ value: String) -> String {
    let quote = UInt8(ascii: "\"")
    let bytes = value.utf8
    guard bytes.count >= 2, bytes.first == quote, bytes.last == quote else { return value }
    return String(Substring(bytes.dropFirst().dropLast()))
  }
}
