import Foundation
import MultishellAppCore

/// A Markdown or SVG tab's page for the web view, loading nothing but images and running no
/// script; see Docs/design/files/rendered-tabs.md.
public enum RenderedPage {
  /// In a `<meta>` before the body; raw HTML can add none, its `<meta>` being escaped.
  private static let contentSecurityPolicy =
    "default-src 'none'; img-src \(RenderedFileURL.scheme): \(RenderedRemoteURL.scheme): data:; "
    + "style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'"

  /// Blocking: cmark and the code blocks' highlighting run here, so callers run it off the
  /// main thread.
  public static func markdown(_ text: String, style: String) -> String {
    document(
      body: MarkdownHTML.body(of: text),
      style: style,
      kind: .markdown,
    )
  }

  /// As an image, which runs no script of its own and fetches nothing it names.
  public static func svg(_ text: String, style: String) -> String {
    let utf8 = Data(XMLDeclaration.declaringUTF8(text).utf8)
    let source = "data:image/svg+xml;base64," + utf8.base64EncodedString()
    return document(
      body: "<img class=\"svg\" src=\"\(source)\" alt=\"\">",
      style: style,
      kind: .svg,
    )
  }

  /// The class a code block's run of `role` carries, for the page's style to colour.
  static func highlightClass(of role: HighlightRole) -> String {
    switch role {
    case .added: "hl-added"
    case .attribute: "hl-attribute"
    case .changed: "hl-changed"
    case .comment: "hl-comment"
    case .function: "hl-function"
    case .keyword: "hl-keyword"
    case .number: "hl-number"
    case .plain: "hl-plain"
    case .punctuation: "hl-punctuation"
    case .removed: "hl-removed"
    case .string: "hl-string"
    case .type: "hl-type"
    }
  }

  private static func document(body: String, style: String, kind: RenderedFileKind) -> String {
    """
    <!DOCTYPE html>
    <html><head><meta charset="utf-8">
    <meta http-equiv="Content-Security-Policy" content="\(contentSecurityPolicy)">
    <meta http-equiv="x-dns-prefetch-control" content="off">
    <style>\(style)</style>
    </head><body class="\(kind.rawValue)"><article>
    \(body)
    </article></body></html>
    """
  }
}
