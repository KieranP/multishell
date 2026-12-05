import Foundation
import MultishellCore
import TestScratch
import TestSupport
import Testing

@testable import MultishellAppCore
@testable import MultishellGitKit

@Suite(.serialized) @MainActor
struct AppModelFileTabOpeningTests {
  @Test func aTextFileOpensInATabAndABinaryOneBeeps() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    harness.model.select(main)
    try Data([0x89, 0x00]).write(to: main.folder.appending(path: "blob.bin"))

    await harness.model.openFileAsTab("README.md", in: main.id)
    await harness.model.openFileAsTab("blob.bin", in: main.id)
    await harness.model.openFileAsTab("README.md", in: main.id)

    #expect(harness.model.workspace.fileTabs.map(\.path) == ["README.md"])
    #expect(harness.platform.beeps == 1)
    let shown = harness.model.workspace.activeWorkspaceTab(in: main.id)?.id
    #expect(shown == harness.model.workspace.fileTabs.first?.id)
  }

  @Test func aClickedPDFOpensInItsDefaultAppAndARequestedOneIsRefused() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    harness.model.select(main)
    let pdf = main.folder.appending(path: "guide.pdf")
    try Data("%PDF-1.7\n\u{0}".utf8).write(to: pdf)

    await harness.model.openFileAsTab("guide.pdf", in: main.id)
    let requested = await harness.model.openFileAsTab("guide.pdf", in: main.id, as: .request)

    #expect(harness.model.workspace.fileTabs.isEmpty)
    #expect(requested == nil)
    #expect(harness.platform.openedInDefaultApplication.map(\.lastPathComponent) == ["guide.pdf"])
    #expect(harness.platform.beeps == 0)
  }

  @Test func aPDFWhoseStartReadsAsTextStillOpensInItsDefaultApp() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    harness.model.select(main)
    try Data().write(to: main.folder.appending(path: "draft.pdf"))

    await harness.model.openFileAsTab("draft.pdf", in: main.id)
    let requested = await harness.model.openFileAsTab("draft.pdf", in: main.id, as: .request)

    #expect(harness.model.workspace.fileTabs.isEmpty)
    #expect(requested == nil)
    #expect(harness.platform.openedInDefaultApplication.map(\.lastPathComponent) == ["draft.pdf"])
  }

  @Test func aFileNamedAsAnImageOpensInATabOnDiskOrGone() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    harness.model.select(main)
    let logo = main.folder.appending(path: "logo.png")
    try await harness.commitFile(
      "logo.png",
      holding: FakeImage.bytes(width: 2, height: 2),
      in: main,
    )
    try FakeImage.bytes(width: 3, height: 3).write(to: main.folder.appending(path: "new.png"))
    try FileManager.default.removeItem(at: logo)
    _ = await harness.model.refreshStatus(of: main.id)

    await harness.model.openFileAsTab("new.png", in: main.id)
    await harness.model.openFileAsTab("logo.png", in: main.id)

    #expect(harness.model.workspace.fileTabs.map(\.path) == ["new.png", "logo.png"])
    #expect(harness.platform.beeps == 0)
  }

  @Test func aFileGoneFromASubmoduleIsJudgedOnTheSubmodulesCopy() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    harness.model.select(main)
    let library = harness.root.appending(path: "library", directoryHint: .isDirectory)
    try await TestRepository.initialise(at: library, withFirstCommit: true)
    try await TestRepository.commit(
      "logo",
      files: ["logo.png": "pixels\n", "notes.txt": "hello\n"],
      in: library,
      using: harness.git,
    )
    _ = try await harness.git.run(
      ["-c", "protocol.file.allow=always", "submodule", "add", "-q", library.path, "vendor/lib"],
      in: main.folder,
    )
    _ = try await harness.git.run(["commit", "-q", "-m", "submodule"], in: main.folder)
    let inside = main.folder.appending(path: "vendor/lib")
    try FileManager.default.removeItem(at: inside.appending(path: "logo.png"))
    try FileManager.default.removeItem(at: inside.appending(path: "notes.txt"))

    await harness.model.openFileAsTab("vendor/lib/logo.png", in: main.id)
    await harness.model.openFileAsTab("vendor/lib/notes.txt", in: main.id)

    #expect(
      harness.model.workspace.fileTabs.map(\.path) == [
        "vendor/lib/logo.png", "vendor/lib/notes.txt",
      ]
    )
    #expect(harness.platform.beeps == 0)
  }

  @Test func aFileGoneFromDiskIsJudgedOnGitsCopy() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    harness.model.select(main)
    try FileManager.default.removeItem(at: main.folder.appending(path: "README.md"))

    await harness.model.openFileAsTab("README.md", in: main.id)

    #expect(harness.model.workspace.fileTabs.map(\.path) == ["README.md"])
  }

  @Test func aLinkInsideTheWorktreeOpensWhatItPointsAtAndOneLeavingItBeeps() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    harness.model.select(main)
    let files = FileManager.default
    try files.createSymbolicLink(
      atPath: main.folder.appending(path: "CLAUDE.md").path,
      withDestinationPath: "README.md",
    )
    let outside = harness.root.appending(path: "outside.txt")
    try "away\n".write(to: outside, atomically: true, encoding: .utf8)
    try files.createSymbolicLink(
      atPath: main.folder.appending(path: "away.txt").path,
      withDestinationPath: outside.path,
    )
    _ = await harness.model.refreshStatus(of: main.id)

    await harness.model.openFileAsTab("CLAUDE.md", in: main.id)
    await harness.model.openFileAsTab("away.txt", in: main.id)

    #expect(harness.model.workspace.fileTabs.map(\.path) == ["README.md"])
    #expect(harness.platform.beeps == 1)
  }

  @Test func aFileUnderAFolderLinkInsideTheWorktreeOpensAtThePathGitCanRead() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    harness.model.select(main)
    let files = FileManager.default
    try "node_modules/\n".write(
      to: main.folder.appending(path: ".gitignore"),
      atomically: true,
      encoding: .utf8,
    )
    let package = main.folder.appending(
      path: "node_modules/.pnpm/pkg",
      directoryHint: .isDirectory,
    )
    try files.createDirectory(at: package, withIntermediateDirectories: true)
    try "export {}\n".write(
      to: package.appending(path: "index.js"),
      atomically: true,
      encoding: .utf8,
    )
    try files.createSymbolicLink(
      atPath: main.folder.appending(path: "node_modules/pkg").path,
      withDestinationPath: ".pnpm/pkg",
    )
    _ = await harness.model.refreshStatus(of: main.id)

    let tab = try #require(
      await harness.model.openFileAsTab("node_modules/pkg/index.js", in: main.id, as: .click)
    )
    try await waitUntil { harness.model.fileTabReadings[tab.id] != nil }

    #expect(tab.path == "node_modules/.pnpm/pkg/index.js")
    #expect(harness.model.fileTabReadings[tab.id]?.content != .unreadable)
  }

  @Test func aFileUnderAFolderLinkLeavingTheWorktreeBeeps() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    harness.model.select(main)
    let files = FileManager.default
    let outside = harness.root.appending(path: "outside", directoryHint: .isDirectory)
    try files.createDirectory(at: outside, withIntermediateDirectories: true)
    try "away\n".write(to: outside.appending(path: "f.txt"), atomically: true, encoding: .utf8)
    let ignored = main.folder.appending(path: "build", directoryHint: .isDirectory)
    try files.createDirectory(at: ignored, withIntermediateDirectories: true)
    try files.createSymbolicLink(
      atPath: ignored.appending(path: "out").path,
      withDestinationPath: outside.path,
    )
    _ = await harness.model.refreshStatus(of: main.id)

    let tab = await harness.model.openFileAsTab("build/out/f.txt", in: main.id, as: .click)

    #expect(tab == nil)
    #expect(harness.model.workspace.fileTabs.isEmpty)
    #expect(harness.platform.beeps == 1)
  }

  @Test func aCommittedLinkWhoseTargetIsGoneBeeps() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    harness.model.select(main)
    try FileManager.default.createSymbolicLink(
      atPath: main.folder.appending(path: "docs.md").path,
      withDestinationPath: "gone.md",
    )
    _ = try await harness.git.run(["add", "docs.md"], in: main.folder)
    _ = try await harness.git.run(["commit", "-q", "-m", "link"], in: main.folder)
    _ = await harness.model.refreshStatus(of: main.id)

    await harness.model.openFileAsTab("docs.md", in: main.id)

    #expect(harness.model.workspace.fileTabs.isEmpty)
    #expect(harness.platform.beeps == 1)
  }
}
