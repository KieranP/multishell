import Foundation

/// What a rendered page's navigation does: only a click or the app's own load leaves
/// the page; see Docs/design/files/rendered-tabs.md.
public enum RenderedNavigation: Equatable {
  case cancel
  case loadOwnPage
  case openLink(URL)
  case scrollWithinPage

  public init(url: URL?, isClick: Bool, opensNewWindow: Bool, page: URL, awaitsOwnLoad: Bool) {
    guard let url else {
      self = .cancel
      return
    }
    if isClick || opensNewWindow {
      let isWithinPage = !opensNewWindow && RenderedLink.isWithinPage(url, page: page)
      self = isWithinPage ? .scrollWithinPage : .openLink(url)
    } else {
      self = awaitsOwnLoad ? .loadOwnPage : .cancel
    }
  }
}
