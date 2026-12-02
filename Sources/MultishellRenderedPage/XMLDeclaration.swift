import Foundation

/// An SVG's `<?xml?>` declaration, which WebKit trusts over a `data:` address's charset:
/// the tab decoded the file, so the page hands WebKit UTF-8 and must say so.
enum XMLDeclaration {
  private static let encoding = try? NSRegularExpression(
    pattern: #"^(\#u{FEFF}?\s*<\?xml\b[^?]*?\bencoding\s*=\s*)(["'])[^"']*\2"#
  )

  static func declaringUTF8(_ text: String) -> String {
    guard let encoding else { return text }
    return encoding.stringByReplacingMatches(
      in: text,
      range: NSRange(text.startIndex..., in: text),
      withTemplate: "$1$2UTF-8$2",
    )
  }
}
