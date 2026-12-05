import Foundation
import Testing

@testable import MultishellCore
@testable import MultishellGitKit

extension WorktreeGitBranchesTests {
  @Test func currentAndLocalBranchesComeFromGit() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    _ = try await fixture.runner.run(["branch", "feature"], in: fixture.project.folder)

    #expect(try await fixture.git.currentBranch(fixture.project) == "main")
    let names = try #require(await fixture.git.branchNames(fixture.project))
    #expect(names.local.sorted() == ["feature", "main"])
  }

  @Test(.enabled(if: FileManager.default.temporaryDirectory.isOnCaseBlindVolume))
  func aNameTheDiskFoldsOntoABranchIsTaken() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    _ = try await fixture.runner.run(["branch", "straße"], in: fixture.project.folder)

    #expect(await fixture.git.branchBlocking("STRASSE", in: fixture.project) == "straße")
  }

  @Test func aBareReftableRepositoryKeepsBranchNamesApartByCase() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    _ = try await fixture.runner.run(["branch", "feat"], in: fixture.project.folder)
    let bare = fixture.root.appendingPathComponent("bare.git", isDirectory: true)
    _ = try await fixture.runner.run(
      ["clone", "-q", "--bare", "--ref-format=reftable", fixture.project.folder.path, bare.path],
      in: fixture.root,
    )

    #expect(await fixture.git.branchBlocking("Feat", in: Project(folder: bare)) == nil)
    #expect(await fixture.git.branchBlocking("feat", in: Project(folder: bare)) == "feat")
  }

  @Test func aTagSharingABranchNameLeavesThePickableNamesBare() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let upstream = fixture.project
    _ = try await fixture.runner.run(["branch", "dup"], in: upstream.folder)
    let clone = fixture.root.appendingPathComponent("clone", isDirectory: true)
    _ = try await fixture.runner.run(
      ["clone", "-q", upstream.folder.path, clone.path],
      in: fixture.root,
    )
    _ = try await fixture.runner.run(["branch", "dup"], in: clone)
    _ = try await fixture.runner.run(["tag", "dup"], in: clone)
    _ = try await fixture.runner.run(["tag", "origin/dup"], in: clone)

    let names = try #require(
      await fixture.git.branchNames(Project(folder: clone))
    )
    #expect(names.local.sorted() == ["dup", "main"])
    #expect(names.remote.sorted() == ["origin/dup", "origin/main"])
  }
}
