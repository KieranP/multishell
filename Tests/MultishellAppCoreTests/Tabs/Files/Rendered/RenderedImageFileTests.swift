import Foundation
import TestScratch
import Testing

@testable import MultishellAppCore

@Suite
struct RenderedImageFileTests {
  private func isPNG(_ url: URL) -> Bool { url.pathExtension == "png" }

  @Test func anImageOrSVGInTheWorktreeIsReadAndAnythingElseIsNot() throws {
    let worktree = try Scratch.directory("rendered-image")
    defer { Scratch.remove(worktree) }
    try Data([1, 2, 3]).write(to: worktree.appending(path: "logo.png"))
    try "<svg/>".write(to: worktree.appending(path: "mark.svg"), atomically: true, encoding: .utf8)
    try "secret".write(
      to: worktree.appending(path: "notes.txt"),
      atomically: true,
      encoding: .utf8,
    )

    #expect(
      RenderedImageFile.read(at: "logo.png", in: worktree, opensAsImage: isPNG)?.bytes
        == Data([1, 2, 3])
    )
    #expect(RenderedImageFile.read(at: "mark.svg", in: worktree, opensAsImage: isPNG) != nil)
    #expect(RenderedImageFile.read(at: "notes.txt", in: worktree, opensAsImage: isPNG) == nil)
    #expect(RenderedImageFile.read(at: "gone.png", in: worktree, opensAsImage: isPNG) == nil)
  }

  @Test func anImageReachedThroughALinkInsideTheWorktreeNamesWhereItLed() throws {
    let worktree = try Scratch.directory("rendered-image")
    defer { Scratch.remove(worktree) }
    try "<svg/>".write(to: worktree.appending(path: "mark.svg"), atomically: true, encoding: .utf8)
    try FileManager.default.createSymbolicLink(
      atPath: worktree.appending(path: "mark.png").path,
      withDestinationPath: "mark.svg",
    )

    let image = RenderedImageFile.read(at: "mark.png", in: worktree, opensAsImage: isPNG)

    #expect(image?.resolvedPath == "mark.svg")
  }

  @Test func anImageReachedThroughALinkOutOfTheWorktreeIsNotRead() throws {
    let root = try Scratch.directory("rendered-image")
    defer { Scratch.remove(root) }
    let worktree = root.appending(path: "worktree", directoryHint: .isDirectory)
    try FileManager.default.createDirectory(at: worktree, withIntermediateDirectories: true)
    try Data([1]).write(to: root.appending(path: "outside.png"))
    try FileManager.default.createSymbolicLink(
      atPath: worktree.appending(path: "inside.png").path,
      withDestinationPath: "../outside.png",
    )

    #expect(RenderedImageFile.read(at: "inside.png", in: worktree, opensAsImage: isPNG) == nil)
  }

  @Test func anImagePastTheImageTabsCapIsNotRead() throws {
    let worktree = try Scratch.directory("rendered-image")
    defer { Scratch.remove(worktree) }
    let large = worktree.appending(path: "large.png")
    FileManager.default.createFile(atPath: large.path, contents: nil)
    let handle = try FileHandle(forWritingTo: large)
    try handle.truncate(atOffset: UInt64(FileTabImageReader.sizeLimit + 1))
    try handle.close()

    #expect(RenderedImageFile.read(at: "large.png", in: worktree, opensAsImage: isPNG) == nil)
  }
}
