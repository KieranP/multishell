import Foundation

/// What a click on a rendered page's link does: a worktree file opens in a tab by the
/// clicked-link rule, a web page in the default browser, anything else beeps.
enum RenderedLink: Equatable, Sendable {
  case file(path: String)
  case refused
  case webPage(URL)

  init(_ url: URL) {
    switch url.scheme?.lowercased() {
    case "http", "https": self = .webPage(url)
    case RenderedFileURL.scheme: self = RenderedFileURL.path(of: url).map(Self.file) ?? .refused
    default: self = .refused
    }
  }

  /// A fragment on the page's own address, which WebKit scrolls to; the path compared
  /// unescaped, as WebKit may spell its escapes otherwise.
  static func isWithinPage(_ url: URL, page: URL) -> Bool {
    guard url.fragment(percentEncoded: true) != nil, let path = RenderedFileURL.path(of: url)
    else { return false }
    return path == RenderedFileURL.path(of: page)
      && url.query(percentEncoded: true) == page.query(percentEncoded: true)
  }
}
