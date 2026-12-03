import Foundation

/// Escapes `<link>`, `<meta>` and `<base>` as cmark's tag filter escapes its own tags;
/// GitHub's sanitizer drops them. Why each: Docs/design/files/rendered-tabs.md.
enum ExtraTagFilter {
  private static let tags = try? NSRegularExpression(
    pattern: "<(/?(?:link|meta|base))(?=[\\s/>]|$)",
    options: [.caseInsensitive],
  )

  static func escaping(_ html: String) -> String {
    guard let tags else { return html }
    return tags.stringByReplacingMatches(
      in: html,
      range: NSRange(html.startIndex..., in: html),
      withTemplate: "&lt;$1",
    )
  }
}
