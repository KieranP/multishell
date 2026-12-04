import Foundation

/// A remote image a rendered page draws, fetched under the same cap as a worktree one.
public struct RenderedRemoteImage: Equatable, Sendable {
  public static let mediaRange = "image/*"

  public let bytes: Data
  public let mimeType: String

  init(bytes: Data, mimeType: String) {
    self.bytes = bytes
    self.mimeType = mimeType
  }

  /// `nil` for anything but an image answered in full.
  public init?(_ reply: HTTPReply) {
    guard reply.status == 200, let mimeType = reply.mimeType, mimeType.hasPrefix("image/")
    else { return nil }
    self.init(bytes: reply.body, mimeType: mimeType)
  }
}
