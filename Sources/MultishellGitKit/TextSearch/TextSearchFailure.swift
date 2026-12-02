/// Git refused a search, an expression it cannot read or a pathspec outside
/// the worktree; `message` is git's own, shown under the field, empty if it said none.
public struct TextSearchFailure: Error, Equatable, Sendable {
  public let message: String
  public let status: Int32
}
