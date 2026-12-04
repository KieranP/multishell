import Foundation
import MultishellHighlight
import cmark_gfm
import cmark_gfm_extensions

/// A Markdown file's HTML as GitHub renders it: cmark-gfm with GitHub's extensions, raw HTML
/// kept but for the tags its tag filter escapes. See Docs/design/files/rendered-tabs.md.
enum MarkdownHTML {
  private static let extensionNames = [
    "table", "strikethrough", "autolink", "tagfilter", "tasklist",
  ]
  /// A soft break as a space rather than GitHub's newline, which looks the same but would
  /// keep find from matching a phrase wrapped in the source.
  private static let options = CMARK_OPT_UNSAFE | CMARK_OPT_FOOTNOTES | CMARK_OPT_NOBREAKS

  static func body(of text: String) -> String {
    cmark_gfm_core_extensions_ensure_registered()
    guard let parser = cmark_parser_new(options) else { return "" }
    defer { cmark_parser_free(parser) }
    for name in extensionNames {
      if let found = cmark_find_syntax_extension(name) {
        cmark_parser_attach_syntax_extension(parser, found)
      }
    }
    cmark_parser_feed(parser, text, text.utf8.count)
    guard let document = cmark_parser_finish(parser) else { return "" }
    defer { cmark_node_free(document) }
    rewrite(document)
    guard
      let html = cmark_render_html(document, options, cmark_parser_get_syntax_extensions(parser))
    else { return "" }
    defer { free(html) }
    return String(cString: html)
  }

  /// Slugs are taken in document order, as repeats number by it.
  private static func rewrite(_ document: CmarkNode) {
    var slugs = HeadingSlugs()
    var highlighter = CodeBlockHighlighter()
    var changes: [() -> Void] = []
    for node in CmarkNodes.all(under: document) {
      let type = cmark_node_get_type(node)
      if type == CMARK_NODE_HEADING {
        let slug = slugs.next(for: CmarkNodes.textOutsideImages(of: node))
        changes.append { anchorHeading(node, slug: slug) }
      } else if type == CMARK_NODE_HTML_BLOCK || type == CMARK_NODE_HTML_INLINE {
        changes.append { rewriteRawHTML(node) }
      } else if type == CMARK_NODE_CODE_BLOCK {
        changes.append { highlightCodeBlock(node, highlighter: &highlighter) }
      } else if type == CMARK_NODE_IMAGE {
        changes.append { routeRemoteImageThroughApp(node) }
      } else if type == CMARK_NODE_LINK {
        changes.append { readSchemeRelativeAddressOverHTTPS(node) }
      }
    }
    for change in changes { change() }
  }

  private static func rewriteRawHTML(_ html: CmarkNode) {
    let literal = CmarkNodes.literal(of: html)
    let filtered = ExtraTagFilter.escaping(literal)
    let rewritten = RemoteImageAddress.throughApp(
      inHTML: SchemeRelativeAddress.overHTTPS(inHTML: filtered)
    )
    if rewritten != literal { cmark_node_set_literal(html, rewritten) }
  }

  private static func anchorHeading(_ heading: CmarkNode, slug: String) {
    guard !slug.isEmpty,
      let anchor = CmarkNodes.node(
        holdingHTML:
          "<a id=\"\(slug.htmlEscaped)\" class=\"anchor\" aria-hidden=\"true\"></a>",
        type: CMARK_NODE_HTML_INLINE,
      )
    else { return }
    if cmark_node_prepend_child(heading, anchor) == 0 { cmark_node_free(anchor) }
  }

  private static func highlightCodeBlock(
    _ block: CmarkNode,
    highlighter: inout CodeBlockHighlighter,
  ) {
    let info = cmark_node_get_fence_info(block).map { String(cString: $0) } ?? ""
    let fenceName = info.split(whereSeparator: \.isWhitespace).first.map(String.init) ?? ""
    let html = CodeBlockHTML.html(
      of: CmarkNodes.literal(of: block),
      fenceName: fenceName,
      highlighter: &highlighter,
    )
    guard let replacement = CmarkNodes.node(holdingHTML: html, type: CMARK_NODE_HTML_BLOCK) else {
      return
    }
    CmarkNodes.replace(block, with: replacement)
  }

  private static func readSchemeRelativeAddressOverHTTPS(_ link: CmarkNode) {
    guard let url = cmark_node_get_url(link).map({ String(cString: $0) }),
      let overHTTPS = SchemeRelativeAddress.overHTTPS(url)
    else { return }
    cmark_node_set_url(link, overHTTPS)
  }

  private static func routeRemoteImageThroughApp(_ image: CmarkNode) {
    guard let written = cmark_node_get_url(image).map({ String(cString: $0) }) else { return }
    let url = SchemeRelativeAddress.overHTTPS(written) ?? written
    guard let throughApp = RemoteImageAddress.throughApp(url) else { return }
    cmark_node_set_url(image, throughApp)
  }
}
