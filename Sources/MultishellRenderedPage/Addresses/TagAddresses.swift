import Foundation

/// The addresses a tag's `src`, `href` or `srcset` holds: a `srcset` one per candidate,
/// before its descriptor, and every other attribute one, its whole value.
enum TagAddresses {
  /// HTML starts an attribute's name after a space, a `/` or the quote ending the last value.
  private static let attributes = try? NSRegularExpression(
    pattern: #"(?<=[\s/"'])(src|href|srcset)\s*=\s*("[^"]*"|'[^']*'|[^\s>"']+)"#,
    options: [.caseInsensitive],
  )

  /// `rewrite` gives an address its new form, or `nil` to leave it as written.
  static func rewriting(
    in tag: String,
    of names: Set<String>,
    _ rewrite: (Substring) -> String?,
  ) -> String {
    guard let attributes else { return tag }
    var rewritten = tag
    let matches = attributes.matches(in: tag, range: NSRange(tag.startIndex..., in: tag))
    for match in matches.reversed() {
      guard let name = Range(match.range(at: 1), in: tag).map({ tag[$0].lowercased() }),
        names.contains(name),
        let value = Range(match.range(at: 2), in: tag),
        let target = Range(match.range(at: 2), in: rewritten)
      else { continue }
      let isQuoted = tag[value].first == "\"" || tag[value].first == "'"
      let inner = isQuoted ? tag[value].dropFirst().dropLast() : tag[value]
      let candidates =
        name == "srcset" ? inner.split(separator: ",", omittingEmptySubsequences: false) : [inner]
      let newInner = candidates.map { candidate in leading(candidate, rewrittenBy: rewrite) }
        .joined(separator: ",")
      let quote = isQuoted ? String(tag[value].prefix(1)) : ""
      rewritten.replaceSubrange(target, with: quote + newInner + quote)
    }
    return rewritten
  }

  /// The candidate with the address after its leading spaces rewritten, and the rest kept.
  private static func leading(
    _ candidate: Substring,
    rewrittenBy rewrite: (Substring) -> String?,
  ) -> String {
    let start = candidate.firstIndex { !$0.isWhitespace } ?? candidate.endIndex
    let end = candidate[start...].firstIndex(where: \.isWhitespace) ?? candidate.endIndex
    guard let address = rewrite(candidate[start..<end]) else { return String(candidate) }
    return candidate[..<start] + address + candidate[end...]
  }
}
