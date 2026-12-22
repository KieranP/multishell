import Darwin
import Foundation
import MultishellCore

enum WorktreeFileCopy {
  /// A directory as APFS clones of up to `pieceLimit` entries, else entry by
  /// entry. Why not one clone, and the limit: Docs/design/hooks.md.
  static func copy(
    _ source: URL,
    to destination: URL,
    pieceLimit: Int = 2000,
    isStopRequested: @escaping @Sendable () -> Bool,
    clone: @escaping @Sendable (URL, URL) -> Bool = cloneWhole,
  ) throws {
    guard isDirectory(source) else {
      try FileManager.default.copyItem(at: source, to: destination)
      return
    }
    guard !isInside(destination, source) else {
      guard !clone(source, destination) else { return }
      try copyEntryByEntry(source, to: destination, isStopRequested: isStopRequested)
      return
    }
    let cloner = WorktreePieceCloner(
      pieceLimit: pieceLimit,
      isStopRequested: isStopRequested,
      clone: clone,
    )
    try cloner.clone(source, to: destination)
  }

  /// Fails on another volume, a disk not APFS, or anything unreadable.
  @Sendable static func cloneWhole(_ source: URL, to destination: URL) -> Bool {
    clonefile(source.path, destination.path, UInt32(CLONE_NOFOLLOW)) == 0
  }

  static func copyWithoutCloning(
    _ source: URL,
    to destination: URL,
    isStopRequested: () -> Bool,
  ) throws {
    guard isDirectory(source) else {
      try FileManager.default.copyItem(at: source, to: destination)
      return
    }
    try copyEntryByEntry(source, to: destination, isStopRequested: isStopRequested)
  }

  /// Closed to other accounts until `copyAttributes`, or a private folder's
  /// files would be open to them for as long as its copy takes.
  static func makePrivateFolder(at url: URL) throws {
    try FileManager.default.createDirectory(
      at: url,
      withIntermediateDirectories: false,
      attributes: [.posixPermissions: 0o700],
    )
  }

  static func copyAttributes(of source: URL, to directory: URL) {
    // Apart, so a volume that takes no extended attributes still gets the mode.
    copyfile(source.path, directory.path, nil, copyfile_flags_t(COPYFILE_XATTR))
    copyfile(source.path, directory.path, nil, copyfile_flags_t(COPYFILE_STAT))
  }

  /// A link to a directory is not one: it is copied as the link.
  private static func isDirectory(_ url: URL) -> Bool {
    let values = try? url.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
    return values?.isDirectory == true && values?.isSymbolicLink != true
  }

  /// A worktree under the folder it is given, whose pieces would never end.
  private static func isInside(_ destination: URL, _ source: URL) -> Bool {
    destination.deletingLastPathComponent().resolvingSymlinksInPath()
      .pathComponents(under: source.resolvingSymlinksInPath()) != nil
  }

  /// Asks `isStopRequested` before each entry, so a large directory ends at
  /// the next file on Cancel.
  private static func copyEntryByEntry(
    _ source: URL,
    to destination: URL,
    isStopRequested: () -> Bool,
  ) throws {
    let manager = FileManager.default
    // Attributes go on last, deepest first: a 0555 folder made first takes no children.
    var made: [(directory: URL, source: URL)] = []
    defer {
      for (directory, source) in made.reversed() { copyAttributes(of: source, to: directory) }
    }
    try makePrivateFolder(at: destination)
    made.append((destination, source))
    // Without this handler the enumerator skips a folder it cannot read, and
    // the copy reads as whole where `copyItem` would have thrown.
    var unread: (any Error)?
    let entries = manager.enumerator(
      at: source,
      includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey],
      options: [.producesRelativePathURLs],
    ) { _, error in
      unread = error
      return false
    }
    do {
      while let entry = entries?.nextObject() as? URL {
        guard !isStopRequested() else { throw WorktreeFileStopped() }
        let target = destination.appendingPathComponent(entry.relativePath)
        let values = try entry.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
        if values.isDirectory == true, values.isSymbolicLink != true {
          try makePrivateFolder(at: target)
          made.append((target, entry))
        } else {
          try manager.copyItem(at: entry, to: target)
        }
      }
      if let unread { throw unread }
    } catch {
      made = []
      removeHalfCopied(destination)
      throw error
    }
  }

  /// Half a directory would read as placed, and nothing places over it.
  static func removeHalfCopied(_ destination: URL) {
    let manager = FileManager.default
    guard (try? manager.removeItem(at: destination)) == nil else { return }
    // A cloned file locked in Finder is not deleted, nor is anything in a read-only folder.
    let entries = manager.enumerator(at: destination, includingPropertiesForKeys: nil)
    while let entry = entries?.nextObject() as? URL {
      lchflags(entry.path, 0)
      guard isDirectory(entry) else { continue }
      try? manager.setAttributes([.posixPermissions: 0o700], ofItemAtPath: entry.path)
    }
    try? manager.removeItem(at: destination)
  }
}
