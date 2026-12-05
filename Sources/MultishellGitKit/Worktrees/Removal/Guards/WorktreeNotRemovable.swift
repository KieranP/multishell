import Foundation

/// The repository itself, handed to a call that removes a worktree. The
/// only guard was a view three modules away; see Docs/design/worktrees/creating-and-removing.md.
public struct WorktreeNotRemovable: Error, CustomStringConvertible {
  public let checkout: URL

  /// The log's form. What the user is shown is `PresentedError`'s.
  public var description: String { "\(checkout.path) is the repository, not a worktree" }
}
