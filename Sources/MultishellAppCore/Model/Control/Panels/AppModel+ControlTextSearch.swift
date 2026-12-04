import MultishellCore
import MultishellGitKit

/// The Files panel's Search page from the command line: the query set and
/// searched afresh, answered once git has; see Docs/design/files/project-search.md.
extension AppModel {
  /// Under a covered or shut window too: only git runs, and nothing need be drawn.
  func replyToSearchFiles(_ query: TextSearchQuery) async -> ControlReply {
    guard let worktree = filesPanelWorktree else { return .refused(.nothingInView) }
    guard coordinator != nil else { return .refused(.gitNotFound) }
    let id = worktree.id
    // Afresh even for the same query: a stale search runs only once its page shows.
    // The list shown for it is kept until the new one is whole, as a rerun's is.
    let isShown = textSearchState(of: id).results?.query == query
    updateTextSearch(of: id) { $0.query = query }
    scheduleTextSearch(of: id, after: .zero, keepingResultsUntilDone: isShown)
    // A search replacing it is waited for too; a rerun after it is not, as a
    // steady writer would queue reruns without end.
    var search = pendingTextSearches[id]
    while let running = search {
      guard await running.valueUnlessCancelled() != nil else { return .refused(.searchCancelled) }
      search = running.isCancelled ? pendingTextSearches[id] : nil
    }
    // A search always lands results, so none means it was cancelled with no successor.
    guard let results = textSearchState(of: id).results else { return .refused(.searchCancelled) }
    return .json(
      TextSearchListing(
        worktree: ControlID.worktree(id),
        query: results.query,
        matchCount: results.matchCount,
        isCapped: results.isCapped,
        failure: results.failure,
        files: results.files.map { file in
          TextSearchListing.File(
            path: file.path,
            matchCount: file.matchCount,
            lines: file.hits.map { hit in
              TextSearchListing.Line(
                line: hit.line,
                text: hit.text,
                isCut: hit.isCutAtStart || hit.isCutAtEnd,
                matchCount: hit.matchCount,
              )
            },
          )
        },
      )
    )
  }
}
