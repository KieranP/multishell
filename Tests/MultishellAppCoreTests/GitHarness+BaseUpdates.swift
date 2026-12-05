import Foundation
import TestSupport
import Testing

@testable import MultishellAppCore
@testable import MultishellCore
@testable import MultishellGitKit

extension GitHarness {
  /// A `feature` worktree with a commit of its own, and `origin/main` one commit
  /// past where it was cut. Both write README.md where `conflicting`.
  func featureBehindOrigin(conflicting: Bool = false) async throws -> Worktree {
    try await addOrigin()
    let feature = try await createWorktree(onBranch: "feature")
    var featureFiles = ["feature.txt": "feature\n"]
    var landedFiles = ["landed.txt": "landed\n"]
    if conflicting {
      featureFiles["README.md"] = "from feature\n"
      landedFiles["README.md"] = "from main\n"
    }
    try await TestRepository.commit(
      "feature work",
      files: featureFiles,
      in: feature.folder,
      using: git,
    )
    try await TestRepository.commit("landed", files: landedFiles, in: project.folder, using: git)
    _ = try await git.run(["push", "-q", "origin", "main"], in: project.folder)
    await model.refreshBranchScan(of: project)
    await model.refreshStatus(of: feature.id, forced: true)
    return feature
  }

  func contains(_ ref: String, in worktree: Worktree) async -> Bool {
    await git.succeeds(["merge-base", "--is-ancestor", ref, "HEAD"], in: worktree.folder)
  }

  /// The one conflicts file written to the drops directory.
  func conflictsFile() throws -> String {
    let files = HandoffDrops.files(in: model.dropsDirectory).filter { drop in
      drop.lastPathComponent.hasPrefix("conflicts-") && drop.pathExtension == "md"
    }
    let file = try #require(files.first)
    #expect(files.count == 1)
    return try String(contentsOf: file, encoding: .utf8)
  }
}
