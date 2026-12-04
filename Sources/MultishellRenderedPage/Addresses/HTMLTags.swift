import Foundation

/// The opening tags in raw HTML, so an attribute rewrite leaves text between them alone.
enum HTMLTags {
  /// A `>` inside a quoted value does not end the tag, and a `<` outside one starts the
  /// next, so a run of unclosed `<a` costs one pass rather than one each.
  private static let openingTag = try? NSRegularExpression(
    pattern: #"<[A-Za-z](?:"[^"]*"|'[^']*'|[^"'<>])*>"#
  )

  static func rewritingEach(in html: String, _ rewrite: (String) -> String) -> String {
    guard let openingTag else { return html }
    var rewritten = html
    let matches = openingTag.matches(in: html, range: NSRange(html.startIndex..., in: html))
    for match in matches.reversed() {
      guard let tag = Range(match.range, in: html), let target = Range(match.range, in: rewritten)
      else { continue }
      rewritten.replaceSubrange(target, with: rewrite(String(html[tag])))
    }
    return rewritten
  }
}
