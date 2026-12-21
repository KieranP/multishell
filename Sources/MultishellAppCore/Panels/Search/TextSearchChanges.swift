/// What changed in a worktree since the search numbered `begunSearch`, for git to
/// say whether any of it could be searched.
struct TextSearchChanges {
  var paths: Set<String> = []
  var hasGitMoved = false
  var begunSearch: Int?

  /// Those from before a later search began go, that search having read them.
  mutating func add(_ later: Self) {
    guard later.begunSearch == begunSearch else {
      self = later
      return
    }
    paths.formUnion(later.paths)
    hasGitMoved = hasGitMoved || later.hasGitMoved
  }
}
