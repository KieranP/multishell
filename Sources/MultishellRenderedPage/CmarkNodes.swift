import cmark_gfm

/// Reads and edits of a cmark tree. A rewrite reads all before it edits: cmark's
/// iterator is undefined over nodes added or freed under it.
enum CmarkNodes {
  /// Every node under `root` and `root` itself, in document order.
  static func all(under root: CmarkNode) -> [CmarkNode] {
    guard let iterator = cmark_iter_new(root) else { return [] }
    defer { cmark_iter_free(iterator) }
    var nodes: [CmarkNode] = []
    while cmark_iter_next(iterator) != CMARK_EVENT_DONE {
      if cmark_iter_get_event_type(iterator) == CMARK_EVENT_ENTER,
        let node = cmark_iter_get_node(iterator)
      {
        nodes.append(node)
      }
    }
    return nodes
  }

  static func literal(of node: CmarkNode) -> String {
    cmark_node_get_literal(node).map { String(cString: $0) } ?? ""
  }

  /// The text a browser reads in `node`, which leaves out an image's alt text.
  static func textOutsideImages(of node: CmarkNode) -> String {
    guard let iterator = cmark_iter_new(node) else { return "" }
    defer { cmark_iter_free(iterator) }
    var text = ""
    var imagesEntered = 0
    while case let event = cmark_iter_next(iterator), event != CMARK_EVENT_DONE {
      guard let child = cmark_iter_get_node(iterator) else { continue }
      let type = cmark_node_get_type(child)
      if type == CMARK_NODE_IMAGE {
        imagesEntered += event == CMARK_EVENT_ENTER ? 1 : -1
      } else if imagesEntered == 0, type == CMARK_NODE_TEXT || type == CMARK_NODE_CODE {
        text += literal(of: child)
      }
    }
    return text
  }

  /// A node holding `html` as written, cmark's own escaping skipped.
  static func node(holdingHTML html: String, type: cmark_node_type) -> CmarkNode? {
    guard let node = cmark_node_new(type) else { return nil }
    cmark_node_set_literal(node, html)
    return node
  }

  /// `node` swapped for `replacement` and freed with its children; where the parent
  /// refuses the replacement, the replacement is freed and the tree left as it was.
  static func replace(_ node: CmarkNode, with replacement: CmarkNode) {
    cmark_node_free(cmark_node_replace(node, replacement) == 1 ? node : replacement)
  }
}
