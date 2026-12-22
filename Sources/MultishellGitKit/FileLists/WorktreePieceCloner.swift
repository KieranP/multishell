import Darwin
import Foundation
import Synchronization

/// Clones a directory a piece at a time, since one clone holds up every other
/// write on the disk until it ends. See Docs/design/hooks.md.
struct WorktreePieceCloner: Sendable {
  private struct Piece {
    let source: URL
    let destination: URL

    func child(_ name: String) -> Self {
      Self(
        source: source.appending(path: name, directoryHint: .notDirectory),
        destination: destination.appending(path: name, directoryHint: .notDirectory),
      )
    }
  }

  private struct Progress {
    var waiting: [Piece]
    var nextLevel: [Piece] = []
    var madeFolders: [Piece] = []
    var failure: (any Error)?
  }

  // A third starves every other writer as one whole clone does.
  private static let workers = 2

  let pieceLimit: Int
  let isStopRequested: @Sendable () -> Bool
  let clone: @Sendable (URL, URL) -> Bool

  /// On a throw takes away what it made, and nothing that was there before it.
  func clone(_ source: URL, to destination: URL) throws {
    var level = [Piece(source: source, destination: destination)]
    var madeFolders: [Piece] = []
    while !level.isEmpty {
      let done = placeLevel(level)
      madeFolders += done.madeFolders
      if let failure = done.failure {
        if !madeFolders.isEmpty { WorktreeFileCopy.removeHalfCopied(destination) }
        throw failure
      }
      level = done.nextLevel
    }
    // Deepest first and only now: a 0555 folder made first takes no children.
    for folder in madeFolders.reversed() {
      WorktreeFileCopy.copyAttributes(of: folder.source, to: folder.destination)
    }
  }

  private func placeLevel(_ level: [Piece]) -> Progress {
    let progress = Mutex(Progress(waiting: level.reversed()))
    DispatchQueue.concurrentPerform(iterations: Self.workers) { _ in
      while let piece = progress.withLock({ $0.failure == nil ? $0.waiting.popLast() : nil }) {
        do {
          try place(piece, recordingIn: progress)
        } catch {
          progress.withLock { $0.failure = $0.failure ?? error }
        }
      }
    }
    return progress.withLock { $0 }
  }

  /// Whole, or its files here and its folders left for the next level.
  private func place(_ piece: Piece, recordingIn progress: borrowing Mutex<Progress>) throws {
    guard !isStopRequested() else { throw WorktreeFileStopped() }
    guard let listing = splitListing(of: piece.source) else {
      try placeWhole(piece)
      return
    }
    try WorktreeFileCopy.makePrivateFolder(at: piece.destination)
    progress.withLock { $0.madeFolders.append(piece) }
    for file in listing.files {
      guard !isStopRequested() else { throw WorktreeFileStopped() }
      try placeWhole(piece.child(file))
    }
    progress.withLock { $0.nextLevel += listing.folders.map(piece.child) }
  }

  /// `nil` for a folder that goes whole: a small one, one with too many files of
  /// its own to clone singly, or one holding a special file.
  private func splitListing(of folder: URL) -> FolderListing? {
    guard FolderListing.tree(at: folder.path, holdsMoreThan: pieceLimit),
      let listing = FolderListing(ofFolderAt: folder.path),
      listing.files.count <= pieceLimit, !listing.holdsSpecialFile
    else { return nil }
    return listing
  }

  /// Gone since it was listed, as a build's temporary file goes. An entry that
  /// cannot be reached is not gone, and its copy has to fail.
  private func isDeleted(_ url: URL) -> Bool {
    var status = stat()
    return lstat(url.path, &status) != 0 && errno == ENOENT
  }

  private func placeWhole(_ piece: Piece) throws {
    guard !clone(piece.source, piece.destination) else { return }
    guard !isDeleted(piece.source) else { return }
    try WorktreeFileCopy.copyWithoutCloning(
      piece.source,
      to: piece.destination,
      isStopRequested: isStopRequested,
    )
  }
}
