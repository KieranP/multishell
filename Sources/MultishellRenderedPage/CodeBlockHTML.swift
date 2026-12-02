import Foundation
import MultishellAppCore
import MultishellHighlight

/// A code block as a `<pre>`, coloured by the file tabs' highlighter through one class per
/// role, which the page's style colours from the theme.
enum CodeBlockHTML {
  static func html(
    of code: String,
    fenceName: String,
    highlighter: inout CodeBlockHighlighter,
  ) -> String {
    let code = code.hasSuffix("\n") ? String(code.dropLast()) : code
    let text = code as NSString
    var html = "<pre class=\"code\"><code>"
    var position = 0
    for run in highlighter.runs(in: code, fenceName: fenceName) {
      html += text.substring(with: NSRange(position..<run.range.lowerBound)).htmlEscaped
      html += "<span class=\"\(RenderedPage.highlightClass(of: run.role))\">"
      html += text.substring(with: NSRange(run.range)).htmlEscaped
      html += "</span>"
      position = run.range.upperBound
    }
    html += text.substring(from: position).htmlEscaped
    return html + "</code></pre>\n"
  }
}
