import MultishellAppCore
import MultishellCore

/// A rendered page's stylesheet: GitHub's Markdown layout in the theme's file colours and
/// the file tab's font, so a page reads as the tab around it does.
public enum RenderedPageStyle {
  /// Prose a little larger than code, as GitHub sets its 16 pt text over 13.6 pt code.
  private static let proseOverCode = 2.0

  public static func css(theme: Theme, font: FileFont) -> String {
    let file = { (key: FileColorKey) in theme.fileRGB(key).css }
    let codeFamily = font.family.map { "\"\($0)\", " } ?? ""
    // Plain runs keep the page's text colour.
    let roleRules = HighlightRole.allCases.filter { $0 != .plain }.map { role in
      ".\(RenderedPage.highlightClass(of: role)) { color: \(theme.highlightRGB(for: role).css); }"
    }
    return """
      html { background: \(file(.background)); }
      body {
        margin: 0; color: \(file(.text));
        font: \(font.size + proseOverCode)px/1.6 -apple-system, system-ui, sans-serif;
      }
      article { max-width: 980px; margin: 0 auto; padding: 24px 32px 48px; box-sizing: border-box; }
      article > :first-child { margin-top: 0; }
      a { color: \(theme.interfaceRGB(.accent, in: .header).css); text-decoration: none; }
      a:hover { text-decoration: underline; }
      h1, h2, h3, h4, h5, h6 { margin: 24px 0 16px; font-weight: 600; line-height: 1.25; }
      h1, h2 { padding-bottom: 0.3em; border-bottom: 1px solid \(file(.divider)); }
      h1 { font-size: 2em; } h2 { font-size: 1.5em; } h3 { font-size: 1.25em; }
      h4 { font-size: 1em; } h5 { font-size: 0.875em; } h6 { font-size: 0.85em; color: \(file(.lineNumber)); }
      p, ul, ol, blockquote, table, pre, details { margin: 0 0 16px; }
      ul, ol { padding-left: 2em; }
      li + li { margin-top: 0.25em; }
      li:has(> input[type=checkbox]) { list-style: none; }
      li > input[type=checkbox] { margin: 0 0.3em 0.25em -1.4em; vertical-align: middle; }
      code, pre { font-family: \(codeFamily)ui-monospace, monospace; font-size: \(font.size)px; }
      code { padding: 0.2em 0.4em; border-radius: 6px; background: \(file(.paddingBackground)); }
      pre.code {
        padding: 16px; border-radius: 6px; overflow: auto; line-height: 1.45;
        background: \(file(.paddingBackground));
      }
      pre code { padding: 0; background: none; }
      blockquote {
        margin-left: 0; padding: 0 1em; color: \(file(.lineNumber));
        border-left: 0.25em solid \(file(.divider));
      }
      table { display: block; width: max-content; max-width: 100%; overflow: auto; border-collapse: collapse; }
      th, td { padding: 6px 13px; border: 1px solid \(file(.divider)); }
      th { font-weight: 600; background: \(file(.paddingBackground)); }
      img { max-width: 100%; }
      hr { height: 0.25em; margin: 24px 0; border: 0; background: \(file(.divider)); }
      body.svg article { max-width: none; height: 100vh; text-align: center; }
      body.svg img { max-height: 100%; vertical-align: top; }
      ::selection { background: \(file(.selectionBackground)); }
      ::highlight(multishell-find) { background-color: \(file(.findMatch)); }
      ::highlight(multishell-find-selected) { background-color: \(file(.selectionBackground)); }
      \(roleRules.joined(separator: "\n"))
      """
  }
}
