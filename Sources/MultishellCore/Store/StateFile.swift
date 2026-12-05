import Foundation

/// Reads and writes a `Workspace` as JSON. Running processes are not
/// persisted; only the sidebar, which tabs should exist, and the settings.
struct StateFile: Sendable {
  private let fileURL: URL
  private let order = SaveOrder()

  /// Whether a file may stand where `save` would write, all but a known absence.
  /// Asked after a failed load, when what is still there is the user's own state.
  var mayBeOnDisk: Bool {
    !fileURL.isKnownAbsent
  }

  /// A link at the path, or at a folder on it, and where it points while nothing is
  /// there: the user's state, away for now. `nil` for a file there, or no link on the path.
  var danglingLink: (link: URL, target: URL)? {
    guard !mayBeOnDisk else { return nil }
    let manager = FileManager.default
    var step = fileURL
    while step.pathComponents.count > 1 {
      if (try? manager.destinationOfSymbolicLink(atPath: step.path)) != nil,
        !manager.fileExists(atPath: step.path)
      {
        return (step, step.linkTarget)
      }
      step = step.deletingLastPathComponent()
    }
    return nil
  }

  private var backupURL: URL {
    BrokenFileBackup.url(for: fileURL)
  }

  init(fileURL: URL = Paths.stateFile) {
    self.fileURL = fileURL
  }

  func issueTicket() -> SaveOrder.Ticket {
    order.issue()
  }

  /// A file that will not read or decode is moved aside, never overwritten.
  /// The read is inside the `do` for that; see Docs/design/state-and-store.md.
  func load() throws -> Workspace {
    if let (link, target) = danglingLink {
      throw DanglingStateFileLink(link: link, target: target)
    }
    guard mayBeOnDisk else { return Workspace() }
    do {
      return try JSONDecoder().decode(Workspace.self, from: try Data(contentsOf: fileURL))
    } catch {
      // Computed once: the name carries a timestamp, and the error must name
      // the file that was actually written.
      let backup = backupURL
      do {
        try setAside(to: backup)
      } catch _ {
        // `_` leaves `error` the decode failure, which both errors report.
        throw UnmovableStateFile(fileURL: fileURL, underlying: error)
      }
      throw UnreadableStateFile(backup: backup, underlying: error)
    }
  }

  /// A link stays, its target's bytes copied aside, so saves still reach the
  /// target; moving the link left a plain file in its place.
  private func setAside(to backup: URL) throws {
    let manager = FileManager.default
    if (try? manager.destinationOfSymbolicLink(atPath: fileURL.path)) != nil {
      try manager.copyItem(at: fileURL.linkTarget, to: backup)
    } else {
      try manager.moveItem(at: fileURL, to: backup)
    }
  }

  @discardableResult
  func save(_ workspace: Workspace) throws -> Int? {
    try save(workspace, as: issueTicket())
  }

  /// The encode is outside the lock, so two saves encode side by side and
  /// only the writes queue. The bytes written, `nil` where a later save landed first.
  @discardableResult
  func save(_ workspace: Workspace, as ticket: SaveOrder.Ticket) throws -> Int? {
    let data = try JSONEncoder.forFile().encode(workspace)
    return try order.land(ticket) {
      // The write would remake the folder where a dotfiles repo or volume was.
      if let (link, target) = danglingLink {
        throw GoneStateFileLinkTarget(link: link, target: target)
      }
      try data.writeAtomicallyCreatingDirectory(to: fileURL.linkTarget)
      return data.count
    }
  }
}
