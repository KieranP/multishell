import Foundation

/// A `//host/path` address, which GitHub reads as `https:`; on the page it would resolve
/// against the worktree's own scheme and fail.
enum SchemeRelativeAddress {
  /// `nil` where `url` names its scheme or no host.
  static func overHTTPS<Address: StringProtocol>(_ url: Address) -> String? {
    url.hasPrefix("//") && !url.hasPrefix("///") ? "https:" + url : nil
  }

  /// Every `src`, `href` and `srcset` address in raw HTML holding one.
  static func overHTTPS(inHTML html: String) -> String {
    HTMLTags.rewritingEach(in: html) { tag in
      TagAddresses.rewriting(in: tag, of: ["src", "href", "srcset"], overHTTPS)
    }
  }
}
