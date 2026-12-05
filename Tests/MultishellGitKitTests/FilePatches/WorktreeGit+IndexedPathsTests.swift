import Foundation
import MultishellCore
import Testing

@testable import MultishellGitKit

@Suite
struct WorktreeGitIndexedPathsTests {
  @Test func oneReadSaysWhichPathsTheIndexHoldsAndLeavesOutUntrackedOnes() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    try await fixture.commit("seed", file: "a.txt", content: "hello\n")
    try fixture.write("new\n", to: "new.txt")

    let indexed = await fixture.git.indexedPaths(["a.txt", "new.txt"], in: fixture.project.folder)

    #expect(indexed == ["a.txt"])
  }
}
