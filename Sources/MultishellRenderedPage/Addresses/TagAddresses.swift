import Foundation

/// The addresses a tag's `src`, `href` or `srcset` holds: a `srcset` one per candidate,
/// before its descriptor, and every other attribute one, its whole value.
enum TagAddresses {
  /// HTML starts an attribute's name after a space, a `/` or the quote ending the last value.
  /// Every attribute is matched in turn, so text in another's value is never taken for one.
  private static let attributes = try? NSRegularExpression(
    pattern: #"(?<=[\s/"'])([^\s"'>/=]+)(?:\s*=\s*("[^"]*"|'[^']*'|[^\s>]+))?"#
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
      // By scalar: a Prepend character before the closing quote joins it into one Character.
      let scalars = tag[value].unicodeScalars
      let quote =
        scalars.count > 1 && scalars.first == scalars.last
        ? scalars.first.flatMap { $0 == "\"" || $0 == "'" ? String($0) : nil } : nil
      let inner = quote == nil ? tag[value] : Substring(scalars.dropFirst().dropLast())
      let candidates =
        name == "srcset" ? inner.split(separator: ",", omittingEmptySubsequences: false) : [inner]
      let newInner = candidates.map { candidate in leading(candidate, rewrittenBy: rewrite) }
        .joined(separator: ",")
      rewritten.replaceSubrange(target, with: (quote ?? "") + newInner + (quote ?? ""))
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
