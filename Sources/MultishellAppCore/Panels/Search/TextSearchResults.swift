import MultishellCore
import MultishellGitKit

/// What one search of a worktree found so far, files in path order; see
/// Docs/design/files/project-search.md.
struct TextSearchResults: Equatable, Sendable {
  /// A minified file git tracks could otherwise hold the list for seconds.
  static let matchLimit = 5_000

  /// The query these answer, which a later edit of the field may have moved past.
  let query: TextSearchQuery
  private(set) var files: [TextSearchFileHits] = []
  private(set) var matchCount = 0
  /// Stopped at `matchLimit`, the rest of the worktree unsearched.
  private(set) var isCapped = false
  /// Git's refusal, an expression it cannot read or a path outside the worktree.
  var failure: String?

  init(query: TextSearchQuery) {
    self.query = query
  }

  /// Adds `batch`, cut at the limit; `true` once full, when the search stops.
  mutating func add(_ batch: [TextSearchFileHits]) -> Bool {
    for file in batch {
      var file = file
      let room = Self.matchLimit - matchCount
      if file.matchCount > room {
        // A first line past the limit, a minified file's, is kept rather than show nothing.
        let firstLine = files.isEmpty ? file.hits.first?.matchCount ?? 0 : 0
        file = file.cut(toMatches: max(room, firstLine))
        isCapped = true
      }
      guard !file.hits.isEmpty else { break }
      matchCount += file.matchCount
      // Each grep sends files in path order; the one for files forced in runs second.
      let index = files.partitioningIndex(where: { $0.path > file.path })
      if index > files.startIndex, files[index - 1].path == file.path {
        files[index - 1] = files[index - 1].appending(file)
      } else {
        files.insert(file, at: index)
      }
      if isCapped { break }
    }
    return isCapped
  }

  /// Whether a listed file is `path` or lies in the folder at `path`. Two searches,
  /// as `built.txt` sorts between `built` and `built/a.js`.
  func listsFile(atOrUnder path: String) -> Bool {
    let exact = files.partitioningIndex(where: { $0.path >= path })
    if exact < files.endIndex, files[exact].path == path { return true }
    let folder = path + "/"
    let inside = files.partitioningIndex(where: { $0.path >= folder })
    return inside < files.endIndex && files[inside].path.isPath(under: path)
  }

  func hit(_ id: TextSearchHitID) -> TextSearchHit? {
    files.first { $0.path == id.path }?.hits.first { $0.line == id.line }
  }
}
