import Foundation
import MultishellCore
import TestScratch
import Testing

@testable import MultishellAppCore

extension GitHarness {
  /// `main` selected with the panel open on Search, each keystroke searched at once.
  func showSearchPage() throws -> Worktree {
    try showSearchPage(on: model)
  }

  func showSearchPage(on model: AppModel<FakeSurface>) throws -> Worktree {
    let main = try #require(worktree(onBranch: "main"))
    model.textSearchDebounce = .zero
    model.select(main)
    model.setFilesPanelMode(.search)
    model.setShowsFilesPanel(true)
    return main
  }

  func write(_ text: String, to path: String, in worktree: Worktree) throws {
    let url = worktree.path.appending(path: path)
    try FileManager.default.createDirectory(
      at: url.deletingLastPathComponent(),
      withIntermediateDirectories: true,
    )
    try text.write(to: url, atomically: true, encoding: .utf8)
  }

  /// Sets the query and waits for git's answer.
  func search(_ query: TextSearchQuery, in worktree: Worktree) async throws {
    model.setTextSearchQuery(query, in: worktree.id)
    try await waitUntil { !model.textSearchState(of: worktree.id).isSearching }
  }

  /// `main` on Search over fake git: the first grep lists a.txt and b.txt, then `gate`;
  /// later ones c.txt and d.txt, touch `root/later-listed`, then `laterGate`.
  func modelOnHeldSearch(
    until gate: URL,
    laterUntil laterGate: URL,
  ) throws -> (AppModel<FakeSurface>, Worktree) {
    let model = try modelOnFakeGit(
      """
      case "$*" in
        *grep*)
          if [ -f "$SCRATCH/searched" ]; then
            printf '%s\\000%s\\000%s\\n' c.txt 1 needle d.txt 1 needle
            touch "$SCRATCH/later-listed"
            \(holdLine(until: laterGate))
            exit 0
          fi
          touch "$SCRATCH/searched"
          printf '%s\\000%s\\000%s\\n' a.txt 1 needle b.txt 1 needle
          \(holdLine(until: gate)) ;;
      esac
      exit 0
      """,
      platform: platform,
    )
    return (model, try showSearchPage(on: model))
  }
}
