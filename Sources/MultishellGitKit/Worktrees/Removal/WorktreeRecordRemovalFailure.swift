import Foundation

/// The directory is gone and git still lists the worktree, or cannot list to say:
/// neither `worktree remove` nor `prune` would let go of the record.
public struct WorktreeRecordRemovalFailure: Error, CustomStringConvertible {
  public let checkout: URL
  public let underlying: any Error

  public var description: String {
    "\(checkout.path) is gone but git still lists it: \(underlying)"
  }
}
