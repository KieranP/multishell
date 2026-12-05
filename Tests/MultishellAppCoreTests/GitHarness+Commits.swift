import Foundation
import TestSupport

@testable import MultishellAppCore
@testable import MultishellCore
@testable import MultishellGitKit

extension GitHarness {
  func commitFile(_ file: String, in worktree: Worktree) async throws {
    try await commitFile(file, holding: Data("\(file)\n".utf8), in: worktree)
  }

  func commitFile(_ file: String, holding data: Data, in worktree: Worktree) async throws {
    try await TestRepository.commit(data, as: file, in: worktree.folder, using: git)
  }

  /// Another branch's work, then `head`'s squashed, off `main` and on no branch:
  /// what a trunk holds after the pull request at `head` is squash-merged.
  func squashOnSideBranch(of head: String) async throws -> String {
    _ = try await git.run(["checkout", "-q", "-b", "side", "main"], in: project.folder)
    _ = try await git.run(["commit", "-q", "--allow-empty", "-m", "other"], in: project.folder)
    _ = try await git.run(["checkout", "-q", head, "--", "."], in: project.folder)
    _ = try await git.run(["commit", "-q", "-m", "squashed"], in: project.folder)
    let tip = try await self.tip(ofBranch: "HEAD")
    _ = try await git.run(["checkout", "-q", "main"], in: project.folder)
    _ = try await git.run(["branch", "-q", "-D", "side"], in: project.folder)
    return tip
  }

  func tip(of worktree: Worktree) async throws -> String {
    try await git.run(["rev-parse", "HEAD"], in: worktree.folder)
      .trimmingCharacters(in: .whitespacesAndNewlines)
  }

  func tip(ofBranch branch: String) async throws -> String {
    try await git.run(["rev-parse", branch], in: project.folder)
      .trimmingCharacters(in: .whitespacesAndNewlines)
  }
}
