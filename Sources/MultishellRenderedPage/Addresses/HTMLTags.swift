import Foundation

/// The opening tags in raw HTML, so an attribute rewrite leaves text between them alone.
enum HTMLTags {
  /// A `>` in a value quoted after `=`, as HTML quotes one, does not end the tag; a `<`
  /// outside one starts the next, so a run of unclosed `<a` costs one pass, not one each.
  private static let openingTag = try? NSRegularExpression(
    pattern: #"<[A-Za-z](?>=\s*"[^"]*"|=\s*'[^']*'|[^<>])*>"#
  )

  static func rewritingEach(in html: String, _ rewrite: (String) -> String) -> String {
    guard let openingTag else { return html }
    // Built forward from the untouched input: converting each match against a string
    // edited in place re-walked it from the start once it held a non-ASCII character.
    var rewritten = ""
    var copied = html.startIndex
    for match in openingTag.matches(in: html, range: NSRange(html.startIndex..., in: html)) {
      guard let tag = Range(match.range, in: html) else { continue }
      rewritten += html[copied..<tag.lowerBound]
      rewritten += rewrite(String(html[tag]))
      copied = tag.upperBound
    }
    return rewritten + html[copied...]
  }
}
