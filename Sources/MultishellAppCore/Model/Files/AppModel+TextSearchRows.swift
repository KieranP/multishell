import Foundation
import MultishellCore
import MultishellGitKit

/// The Search page's rows: files, their matching lines, the one selected and
/// opening it; see Docs/design/files/project-search.md.
extension AppModel {
  public func textSearchRows(of id: Worktree.ID) -> [TextSearchRow] {
    let state = textSearchState(of: id)
    guard let results = state.results else { return [] }
    var rows: [TextSearchRow] = []
    for file in results.files {
      let isCollapsed = state.collapsedPaths.contains(file.path)
      rows.append(
        .file(
          TextSearchFileRow(path: file.path, matchCount: file.matchCount, isCollapsed: isCollapsed)
        )
      )
      guard !isCollapsed else { continue }
      for hit in file.hits {
        let isSelected = state.selectedHit == TextSearchHitID(path: file.path, line: hit.line)
        rows.append(.hit(TextSearchHitRow(hit, in: file.path, isSelected: isSelected)))
      }
    }
    return rows
  }

  public func toggleTextSearchFile(_ path: String, in id: Worktree.ID) {
    updateTextSearch(of: id) { state in
      if state.collapsedPaths.remove(path) == nil { state.collapsedPaths.insert(path) }
    }
  }

  /// The field's Up and Down, through the lines shown, collapsed files' skipped;
  /// none selected, Down takes the first and Up the last.
  public func stepTextSearchSelection(_ direction: CycleDirection, in id: Worktree.ID) {
    let hits = textSearchHitsInOrder(of: id)
    let selected = textSearchState(of: id).selectedHit
    // A line whose file was collapsed since is stepped from where it sits.
    let next: TextSearchListedHit? =
      switch (direction, selected.flatMap { hit in hits.firstIndex { $0.id == hit } }) {
      case (.next, nil): hits.first(where: \.isShown)
      case (.previous, nil): hits.last(where: \.isShown)

      case (.next, let at?):
        hits[(at + 1)...].first(where: \.isShown) ?? hits[...at].last(where: \.isShown)

      case (.previous, let at?):
        hits[..<at].last(where: \.isShown) ?? hits[at...].first(where: \.isShown)
      }
    guard let next else { return }
    updateTextSearch(of: id) { $0.selectedHit = next.id }
  }

  /// The field's Return: the selected line, else the first shown, once the rows
  /// answer the text typed rather than the text before.
  public func openSelectedTextSearchHit(in id: Worktree.ID) async {
    while textSearchState(of: id).results?.query != textSearchState(of: id).query,
      pendingTextSearches[id] != nil
    {
      await nextTextSearchChange()
    }
    let hits = textSearchHitsInOrder(of: id)
    let selected = textSearchState(of: id).selectedHit
    guard
      let hitID = selected.flatMap({ hit in hits.contains { $0.id == hit } ? hit : nil })
        ?? hits.first(where: \.isShown)?.id
    else { return }
    await openTextSearchHit(hitID, in: id)
  }

  /// The file's tab, its find bar up on the text that matched and that line's
  /// match selected.
  public func openTextSearchHit(_ hitID: TextSearchHitID, in id: Worktree.ID) async {
    updateTextSearch(of: id) { $0.selectedHit = hitID }
    let hit = textSearchState(of: id).results?.hit(hitID)
    let opened = await openFileAsTab(hitID.path, in: id, as: .click)
    forgetUnreadFileListings()
    guard let tab = opened, let hit, let range = hit.matches.first else { return }
    let matched = hit.text.utf16Slice(range)
    guard !matched.isEmpty else { return }
    fileFindMatchRequests[tab.id] = FileFindMatchRequest(
      text: matched,
      line: hitID.line,
      column: hit.textOffset + range.lowerBound,
    )
    openFind(on: matched, in: tab.id)
  }

  /// The highest line number listed, which a row draws hidden to size its number column.
  public func textSearchWidestLineNumber(of id: Worktree.ID) -> Int {
    let files = textSearchState(of: id).results?.files ?? []
    return files.lazy.compactMap { $0.hits.last?.line }.max() ?? 0
  }

  /// A search under way always writes its state again, landing, failing or
  /// replaced, so this never waits on nothing.
  private func nextTextSearchChange() async {
    await withCheckedContinuation { continuation in
      withObservationTracking {
        _ = textSearchStates
      } onChange: {
        continuation.resume()
      }
    }
  }

  private func textSearchHitsInOrder(of id: Worktree.ID) -> [TextSearchListedHit] {
    let state = textSearchState(of: id)
    return (state.results?.files ?? []).flatMap { file in
      let isShown = !state.collapsedPaths.contains(file.path)
      return file.hits.map { hit in
        TextSearchListedHit(
          id: TextSearchHitID(path: file.path, line: hit.line),
          isShown: isShown,
        )
      }
    }
  }
}
