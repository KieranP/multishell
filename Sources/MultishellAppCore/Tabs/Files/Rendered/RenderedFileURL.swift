import Foundation
import MultishellCore

/// A worktree file's address in a rendered page: links and images resolve from its folder
/// as on GitHub, and the web view asks the app for each image instead of reading the disk.
public enum RenderedFileURL {
  public static let scheme = "multishell-file"
  private static let host = "worktree"

  /// `path` is relative to the worktree.
  public static func url(ofFileAt path: String) -> URL {
    var components = URLComponents()
    components.scheme = scheme
    components.host = host
    components.path = "/" + path
    return components.url ?? URL(fileURLWithPath: "/")
  }

  /// Relative to the worktree, its query and fragment dropped; `nil` for another scheme
  /// or host, or a path no tab could hold. WebKit has already resolved any `..`.
  public static func path(of url: URL) -> String? {
    guard url.scheme?.lowercased() == scheme, url.host() == host else { return nil }
    let path = String(url.path(percentEncoded: false).drop { $0 == "/" })
    return FileTab.isContained(path) ? path : nil
  }
}
