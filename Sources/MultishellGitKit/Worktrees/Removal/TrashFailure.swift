import Foundation

/// The platform could not move the worktree directory to the Trash. The
/// worktree is still there and still registered.
public struct TrashFailure: Error, CustomStringConvertible {
  public let checkout: URL
  public let underlying: any Error

  public var description: String {
    "\(checkout.path) could not be moved to the Trash: \(underlying)"
  }
}
