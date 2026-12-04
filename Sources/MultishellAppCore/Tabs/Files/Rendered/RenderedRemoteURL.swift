import Foundation

/// A remote image's address in a rendered page: WebKit hands no `https:` load to the app,
/// so the page names the image under the app's own scheme and the app fetches it.
public enum RenderedRemoteURL {
  public static let scheme = "multishell-remote"
  private static let webScheme = "https"

  /// `nil` for anything but an `https:` address.
  public static func url(of webAddress: URL) -> URL? {
    swapScheme(of: webAddress, from: webScheme, to: scheme)
  }

  public static func webAddress(of url: URL) -> URL? {
    swapScheme(of: url, from: scheme, to: webScheme)
  }

  private static func swapScheme(of url: URL, from old: String, to new: String) -> URL? {
    guard url.scheme?.lowercased() == old, url.host() != nil,
      var components = URLComponents(url: url, resolvingAgainstBaseURL: false)
    else { return nil }
    components.scheme = new
    return components.url
  }
}
