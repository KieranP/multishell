import Foundation

/// Bold where a person reads the help on a terminal; plain where it is piped,
/// as an agent reads it, or where `NO_COLOR` or a dumb terminal asks.
struct TextStyle {
  let isBold: Bool

  init(isTerminal: Bool, environment: [String: String]) {
    let asksPlain = !(environment["NO_COLOR"] ?? "").isEmpty || environment["TERM"] == "dumb"
    isBold = isTerminal && !asksPlain
  }

  /// For what is written to `descriptor`: `STDOUT_FILENO` or `STDERR_FILENO`.
  init(writingTo descriptor: Int32, environment: [String: String]) {
    self.init(isTerminal: isatty(descriptor) == 1, environment: environment)
  }

  func bold(_ text: String) -> String {
    isBold ? "\u{1B}[1m\(text)\u{1B}[22m" : text
  }
}
