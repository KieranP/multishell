import Foundation
import MultishellAppCore

/// A remote image named under the app's scheme, so the app fetches it from a public
/// address alone; see Docs/design/files/rendered-tabs.md.
enum RemoteImageAddress {
  private static let webPrefix = "https://"

  /// `nil` where `url` is not an `https:` address.
  static func throughApp(_ url: String) -> String? {
    guard url.lowercased().hasPrefix(webPrefix), let web = URL(string: url) else { return nil }
    return RenderedRemoteURL.url(of: web)?.absoluteString
  }

  /// Every image `src` and `srcset` address in raw HTML that is `https:`, swapped as
  /// written: no parse, so nothing in it is encoded afresh.
  static func throughApp(inHTML html: String) -> String {
    HTMLTags.rewritingEach(in: html) { tag in
      TagAddresses.rewriting(in: tag, of: ["src", "srcset"]) { address in
        guard address.lowercased().hasPrefix(webPrefix) else { return nil }
        return "\(RenderedRemoteURL.scheme)://" + address.dropFirst(webPrefix.count)
      }
    }
  }
}
