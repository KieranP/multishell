/// A heading and the entries under it, their summaries lined up in a column
/// as wide as the longest name with a summary needs.
struct HelpGroup {
  let title: String
  let entries: [HelpEntry]

  func rendered(style: TextStyle) -> String {
    let column = (entries.filter { !$0.summary.isEmpty }.map(\.name.count).max() ?? 0) + 2
    let lines = entries.map { entry in
      guard !entry.summary.isEmpty else { return "  " + style.bold(entry.name) }
      let padding = String(repeating: " ", count: column - entry.name.count)
      return "  " + style.bold(entry.name) + padding + entry.summary
    }
    return ([style.bold(title)] + lines).joined(separator: "\n")
  }
}
