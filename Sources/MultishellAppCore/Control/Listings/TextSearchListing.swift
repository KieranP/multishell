import MultishellCore

/// What `multishell files search` prints: the Search page's query and what git
/// found for it, as the page lists it.
struct TextSearchListing: Encodable, Equatable {
  struct File: Encodable, Equatable {
    /// Relative to the worktree.
    let path: String
    let matchCount: Int
    let lines: [Line]
  }

  struct Line: Encodable, Equatable {
    let line: Int
    /// Cut to 1,000 UTF-16 units around its first match.
    let text: String
    let isCut: Bool
    let matchCount: Int
  }

  /// Its worktree's `ControlID`.
  let worktree: String
  let query: TextSearchQuery
  let matchCount: Int
  /// Stopped at 5,000 matches, the rest unsearched.
  let isCapped: Bool
  /// Git's refusal, such as an expression it cannot read.
  let failure: String?
  let files: [File]
}
