import Foundation
import MultishellCore
import MultishellGitKit

/// The panel's Search page: its query, and git searching the worktree for it;
/// see Docs/design/files/project-search.md.
extension AppModel {
  public func textSearchState(of id: Worktree.ID) -> TextSearchState {
    textSearchStates[id] ?? TextSearchState()
  }

  /// The field's, the toggles' and the paths field's. A search waits for the next key;
  /// the results stay till new ones come, or till it ends if they answer the query.
  public func setTextSearchQuery(_ query: TextSearchQuery, in id: Worktree.ID) {
    let state = textSearchState(of: id)
    guard state.query != query else { return }
    updateTextSearch(of: id) { $0.query = query }
    scheduleTextSearch(
      of: id,
      after: textSearchDebounce,
      keepingResultsUntilDone: state.results?.query == query,
    )
  }

  /// Searched again from the start, the old results kept until the new run ends.
  func rerunTextSearch(of id: Worktree.ID) {
    guard !textSearchState(of: id).query.isEmpty else { return }
    guard pendingTextSearches[id] == nil else {
      textSearchesAskedAgain.insert(id)
      return
    }
    scheduleTextSearch(of: id, after: .zero, keepingResultsUntilDone: true)
  }

  /// Ends any search of `id` under way. Each batch git hands back is shown as it
  /// comes, unless `keepsResults`: a rerun swapping a whole list in at once.
  func scheduleTextSearch(
    of id: Worktree.ID,
    after delay: Duration,
    keepingResultsUntilDone keepsResults: Bool = false,
  ) {
    pendingTextSearches[id]?.cancel()
    pendingTextSearches[id] = nil
    textSearchesAskedAgain.remove(id)
    staleTextSearches.remove(id)
    ignoredChangesSinceTextSearch[id] = nil
    guard let worktree = workspace.worktree(id) else { return }
    textSearchesBegun[id, default: 0] += 1
    let query = textSearchState(of: id).query
    guard !query.isEmpty else {
      updateTextSearch(of: id) { state in
        state.results = nil
        state.isSearching = false
      }
      return
    }
    guard let git = coordinator?.git else {
      var results = TextSearchResults(query: query)
      results.failure = t("error.git-not-found-message")
      landTextSearch(results, in: id, isDone: true)
      return
    }
    updateTextSearch(of: id) { $0.isSearching = true }
    pendingTextSearches[id] = Task { @MainActor [weak self] in
      if delay > .zero { try? await Task.sleep(for: delay) }
      guard !Task.isCancelled else { return }
      // git reads every change made before it starts, those during the wait included.
      self?.textSearchesAskedAgain.remove(id)
      var results = TextSearchResults(query: query)
      do {
        for try await batch in git.searchText(
          query,
          in: worktree.folder,
          stoppingAfter: TextSearchResults.matchLimit,
        ) {
          guard let self, !Task.isCancelled else { return }
          let isFull = results.add(batch)
          if !keepsResults { landTextSearch(results, in: id, isDone: false) }
          if isFull { break }
        }
      } catch let failure as TextSearchFailure {
        results.failure =
          failure.message.isEmpty
          ? t("text-search.git-failed-silently", String(failure.status)) : failure.message
      } catch {
        results.failure = error.localizedDescription
      }
      guard let self, !Task.isCancelled else { return }
      pendingTextSearches[id] = nil
      landTextSearch(results, in: id, isDone: true)
      if textSearchesAskedAgain.remove(id) != nil { rerunTextSearchOrMarkItStale(of: id) }
    }
  }

  private func landTextSearch(_ results: TextSearchResults, in id: Worktree.ID, isDone: Bool) {
    updateTextSearch(of: id) { state in
      // Another query's list shows every file and no line picked from the last;
      // the old list kept its rows till now.
      if state.results?.query != results.query {
        state.collapsedPaths = []
        state.selectedHit = nil
      }
      state.results = results
      if isDone { state.isSearching = false }
    }
  }

  /// One observed write, and none where nothing changed: every row reads the state.
  /// None for a removed worktree, whose field can still send a key.
  func updateTextSearch(of id: Worktree.ID, _ change: (inout TextSearchState) -> Void) {
    guard workspace.worktree(id) != nil else { return }
    var state = textSearchState(of: id)
    change(&state)
    setIfChanged(\.textSearchStates[id], state)
  }

  /// The field's, once on screen: `true` once per Cmd+Shift+S that opened its page.
  public func takeTextSearchFieldRequest(_ id: Worktree.ID) -> Bool {
    // An observed `remove` of nothing still redraws every field.
    guard textSearchFieldRequests.contains(id) else { return false }
    textSearchFieldRequests.remove(id)
    return true
  }

  func forgetTextSearches(of gone: Set<Worktree.ID>) {
    for id in gone {
      pendingTextSearches[id]?.cancel()
      pendingTextSearches[id] = nil
    }
    textSearchesAskedAgain.subtract(gone)
    staleTextSearches.subtract(gone)
    for id in gone {
      ignoredChangesSinceTextSearch[id] = nil
      textSearchesBegun[id] = nil
    }
    setIfChanged(\.textSearchFieldRequests, textSearchFieldRequests.subtracting(gone))
    setIfChanged(\.textSearchStates, textSearchStates.filter { !gone.contains($0.key) })
  }
}
