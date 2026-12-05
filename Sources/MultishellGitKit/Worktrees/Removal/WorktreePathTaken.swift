import Foundation

/// Something other than the worktree sits at its path, and git will not let
/// go of the record while it does; the directory is left alone.
public struct WorktreePathTaken: Error, CustomStringConvertible {
  public let checkout: URL

  /// The log's form. What the user is shown is `PresentedError`'s.
  public var description: String { "\(checkout.path) is not this worktree's checkout" }
}
