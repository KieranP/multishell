import Foundation
import Synchronization
import TestScratch
import Testing

@testable import MultishellGitKit

extension WorktreeFileCopyTests {
  @Test func aDirectoryPastThePieceLimitIsNeverHeldByOneClone() throws {
    let source = try packages(6, filesEach: 4)
    let destination = root.appending(path: "copied")
    let cloned = Recorder<String>()

    try WorktreeFileCopy.copy(
      source,
      to: destination,
      pieceLimit: 10,
      isStopRequested: { false },
      clone: { from, to in
        cloned.record(from.lastPathComponent)
        return WorktreeFileCopy.cloneWhole(from, to: to)
      },
    )

    #expect(cloned.received.sorted() == (0..<6).map { "p\($0)" } + ["top.txt"])
    #expect(try entries(under: destination) == entries(under: source))
  }

  @Test func aDirectoryWithinThePieceLimitIsOneClone() throws {
    let source = try packages(2, filesEach: 1)
    let cloned = CallCounter()

    try WorktreeFileCopy.copy(
      source,
      to: root.appending(path: "copied"),
      pieceLimit: 10,
      isStopRequested: { false },
      clone: { from, to in
        _ = cloned.next()
        return WorktreeFileCopy.cloneWhole(from, to: to)
      },
    )

    #expect(cloned.next() == 1)
  }

  @Test func aFolderWithMoreFilesOfItsOwnThanAPieceHoldsIsOneClone() throws {
    let source = try packages(1, filesEach: 30)
    let destination = root.appending(path: "copied")
    let cloned = Recorder<String>()

    try WorktreeFileCopy.copy(
      source,
      to: destination,
      pieceLimit: 10,
      isStopRequested: { false },
      clone: { from, to in
        cloned.record(from.lastPathComponent)
        return WorktreeFileCopy.cloneWhole(from, to: to)
      },
    )

    #expect(cloned.received.sorted() == ["p0", "top.txt"])
    #expect(try entries(under: destination) == entries(under: source))
  }

  @Test func atMostTwoPiecesAreClonedAtOnce() throws {
    let source = try packages(40, filesEach: 2)
    let running = Mutex((now: 0, most: 0))

    try WorktreeFileCopy.copy(
      source,
      to: root.appending(path: "copied"),
      pieceLimit: 10,
      isStopRequested: { false },
      clone: { from, to in
        running.withLock { count in
          count.now += 1
          count.most = max(count.most, count.now)
        }
        defer { running.withLock { $0.now -= 1 } }
        return WorktreeFileCopy.cloneWhole(from, to: to)
      },
    )

    #expect((1...2).contains(running.withLock { $0.most }))
  }

  @Test func aCancelBetweenPiecesTakesAwayTheClonedOnesReadOnlyFoldersIncluded() throws {
    let source = try packages(12, filesEach: 2)
    let folders = (0..<12).map { source.appending(path: "p\($0)") }
    for folder in folders { try setMode(0o555, of: folder) }
    defer { for folder in folders { try? setMode(0o755, of: folder) } }
    let destination = root.appending(path: "copied")
    let cloned = CallCounter()
    let isStopped = Atomic(false)

    #expect(throws: WorktreeFileStopped.self) {
      try WorktreeFileCopy.copy(
        source,
        to: destination,
        pieceLimit: 10,
        isStopRequested: { isStopped.load(ordering: .relaxed) },
        clone: { from, to in
          if cloned.next() == 5 { isStopped.store(true, ordering: .relaxed) }
          return WorktreeFileCopy.cloneWhole(from, to: to)
        },
      )
    }

    #expect(cloned.next() < 12)
    #expect(!FileManager.default.fileExists(atPath: destination.path))
  }

  @Test func aFolderTakenInPiecesKeepsItsModeAndExtendedAttributes() throws {
    let source = try packages(6, filesEach: 4)
    #expect(setxattr(source.path, "user.kept", "v", 1, 0, 0) == 0)
    try setMode(0o555, of: source)
    let destination = root.appending(path: "copied")
    defer { for folder in [source, destination] { try? setMode(0o755, of: folder) } }

    try WorktreeFileCopy.copy(
      source,
      to: destination,
      pieceLimit: 10,
      isStopRequested: { false },
      clone: { from, to in
        from != source && WorktreeFileCopy.cloneWhole(from, to: to)
      },
    )

    let mode = try FileManager.default.attributesOfItem(atPath: destination.path)[.posixPermissions]
    #expect(mode as? Int == 0o555)
    #expect(getxattr(destination.path, "user.kept", nil, 0, 0, 0) == 1)
  }

  /// `clonefile` takes a pipe inside a folder and refuses one on its own.
  @Test func aFolderHoldingAPipeIsOneCloneWhateverItsSize() throws {
    let source = try packages(6, filesEach: 4)
    #expect(mkfifo(source.appending(path: "pipe").path, 0o644) == 0)
    let destination = root.appending(path: "copied")
    let cloned = CallCounter()

    try WorktreeFileCopy.copy(
      source,
      to: destination,
      pieceLimit: 10,
      isStopRequested: { false },
      clone: { from, to in
        _ = cloned.next()
        return WorktreeFileCopy.cloneWhole(from, to: to)
      },
    )

    #expect(cloned.next() == 1)
    #expect(try entries(under: destination) == entries(under: source))
  }

  @Test func aPieceDeletedBeforeItsTurnIsPassedOver() throws {
    let source = try packages(6, filesEach: 4)
    let destination = root.appending(path: "copied")

    try WorktreeFileCopy.copy(
      source,
      to: destination,
      pieceLimit: 10,
      isStopRequested: { false },
      clone: { from, to in
        if from.lastPathComponent == "p3" { try? FileManager.default.removeItem(at: from) }
        return WorktreeFileCopy.cloneWhole(from, to: to)
      },
    )

    #expect(!FileManager.default.fileExists(atPath: destination.appending(path: "p3").path))
    #expect(try entries(under: destination) == entries(under: source))
  }

  @Test func aPieceTheCloneCannotTakeIsWalkedAndTheRestStillCloned() throws {
    let source = try packages(6, filesEach: 4)
    let destination = root.appending(path: "copied")

    try WorktreeFileCopy.copy(
      source,
      to: destination,
      pieceLimit: 10,
      isStopRequested: { false },
      clone: { from, to in
        !["p2", "top.txt"].contains(from.lastPathComponent)
          && WorktreeFileCopy.cloneWhole(from, to: to)
      },
    )

    #expect(try entries(under: destination) == entries(under: source))
  }

  @Test func aFolderHoldingTheWorktreeItIsCopiedIntoIsNotSplit() throws {
    let source = try packages(6, filesEach: 4)
    let cloned = Recorder<URL>()

    try WorktreeFileCopy.copy(
      source,
      to: source.appending(path: "p0/modules"),
      pieceLimit: 10,
      isStopRequested: { false },
      clone: { from, _ in
        cloned.record(from)
        return true
      },
    )

    #expect(cloned.received == [source])
  }

  @Test func aFolderAlreadyAtTheDestinationIsLeftAsItWas() throws {
    let source = try packages(6, filesEach: 4)
    let destination = root.appending(path: "copied")
    let theirs = destination.appending(path: "theirs.txt")
    try FileManager.default.createDirectory(at: destination, withIntermediateDirectories: true)
    try "kept".write(to: theirs, atomically: true, encoding: .utf8)

    #expect(throws: CocoaError.self) {
      try WorktreeFileCopy.copy(
        source,
        to: destination,
        pieceLimit: 10,
        isStopRequested: { false },
      )
    }

    #expect(try entries(under: destination) == ["theirs.txt"])
  }

  @Test func aFileThatCannotBeCopiedPartWayThroughLeavesNoHalfCopy() throws {
    let source = try packages(6, filesEach: 4)
    let unreadable = source.appending(path: "top.txt")
    try setMode(0o000, of: unreadable)
    defer { try? setMode(0o644, of: unreadable) }
    let destination = root.appending(path: "copied")

    #expect(throws: CocoaError.self) {
      try WorktreeFileCopy.copy(
        source,
        to: destination,
        pieceLimit: 10,
        isStopRequested: { false },
        clone: { from, to in
          from != unreadable && WorktreeFileCopy.cloneWhole(from, to: to)
        },
      )
    }

    #expect(!FileManager.default.fileExists(atPath: destination.path))
  }

  @Test(arguments: [true, false])
  func aPrivateFolderIsNeverOpenToOthersWhileItsCopyIsUnderWay(clones: Bool) throws {
    let source = try packages(6, filesEach: 4)
    try setMode(0o700, of: source)
    let destination = root.appending(path: "copied")
    let modes = Recorder<Int?>()
    let recordMode: @Sendable () -> Void = {
      let attributes = try? FileManager.default.attributesOfItem(atPath: destination.path)
      if let attributes { modes.record(attributes[.posixPermissions] as? Int) }
    }

    try WorktreeFileCopy.copy(
      source,
      to: destination,
      pieceLimit: clones ? 10 : 1000,
      isStopRequested: {
        recordMode()
        return false
      },
      clone: { from, to in clones && WorktreeFileCopy.cloneWhole(from, to: to) },
    )

    #expect(!modes.received.isEmpty)
    #expect(modes.received.allSatisfy { $0 == 0o700 })
  }

  @Test func aFolderWhoseEntriesCannotBeReachedFailsRatherThanArrivingEmpty() throws {
    let source = try packages(12, filesEach: 1)
    try setMode(0o444, of: source)
    defer { try? setMode(0o755, of: source) }
    let destination = root.appending(path: "copied")

    #expect(throws: CocoaError.self) {
      try WorktreeFileCopy.copy(
        source,
        to: destination,
        pieceLimit: 10,
        isStopRequested: { false },
      )
    }

    #expect(!FileManager.default.fileExists(atPath: destination.path))
  }

  @Test func aFolderSwappedForALinkOnceListedIsNotFollowedOut() throws {
    let source = try packages(12, filesEach: 12)
    let outside = root.appending(path: "outside")
    let swapped = source.appending(path: "p3")
    try FileManager.default.createDirectory(
      at: outside.appending(path: "folder"),
      withIntermediateDirectories: true,
    )
    for index in 0..<8 {
      for folder in [outside, outside.appending(path: "folder")] {
        try "secret".write(
          to: folder.appending(path: "s\(index)"),
          atomically: true,
          encoding: .utf8,
        )
      }
    }
    let destination = root.appending(path: "copied")

    try WorktreeFileCopy.copy(
      source,
      to: destination,
      pieceLimit: 10,
      isStopRequested: { false },
      clone: { from, to in
        if from.lastPathComponent == "top.txt" {
          try? FileManager.default.removeItem(at: swapped)
          try? FileManager.default.createSymbolicLink(at: swapped, withDestinationURL: outside)
        }
        return WorktreeFileCopy.cloneWhole(from, to: to)
      },
    )

    let copied = destination.appending(path: "p3").path
    #expect(try FileManager.default.destinationOfSymbolicLink(atPath: copied) == outside.path)
  }

  @Test func aCancelTakesAwayTheClonedFilesThatAreLocked() throws {
    let source = try packages(6, filesEach: 4)
    let destination = root.appending(path: "copied")
    let lockedIn = { (folder: URL) in (0..<6).map { folder.appending(path: "p\($0)/f0").path } }
    for path in lockedIn(source) { #expect(chflags(path, UInt32(UF_IMMUTABLE)) == 0) }
    defer { for path in lockedIn(source) + lockedIn(destination) { chflags(path, 0) } }
    let isPackageCloned = Atomic(false)

    #expect(throws: WorktreeFileStopped.self) {
      try WorktreeFileCopy.copy(
        source,
        to: destination,
        pieceLimit: 10,
        isStopRequested: { isPackageCloned.load(ordering: .relaxed) },
        clone: { from, to in
          let isWhole = WorktreeFileCopy.cloneWhole(from, to: to)
          if from.lastPathComponent != "top.txt" {
            isPackageCloned.store(true, ordering: .relaxed)
          }
          return isWhole
        },
      )
    }

    #expect(!FileManager.default.fileExists(atPath: destination.path))
  }

  private func packages(_ count: Int, filesEach: Int) throws -> URL {
    let source = root.appending(path: "modules")
    for package in 0..<count {
      let folder = source.appending(path: "p\(package)")
      try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
      for file in 0..<filesEach {
        try "\(package).\(file)".write(
          to: folder.appending(path: "f\(file)"),
          atomically: true,
          encoding: .utf8,
        )
      }
    }
    try "top".write(to: source.appending(path: "top.txt"), atomically: true, encoding: .utf8)
    return source
  }

  private func entries(under folder: URL) throws -> [String] {
    try FileManager.default.subpathsOfDirectory(atPath: folder.path).sorted()
  }

  private func setMode(_ mode: Int, of folder: URL) throws {
    try FileManager.default.setAttributes([.posixPermissions: mode], ofItemAtPath: folder.path)
  }
}
