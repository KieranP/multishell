import Foundation

/// Putting an agent's hooks into its file on disk and taking them out again;
/// the merging itself is in `+Merging`. See Docs/design/agents/reports-and-hooks.md.
extension AgentHookIntegration {
  public func install(
    into file: URL,
    helper: String = AgentHookCatalogue.helperReference,
  ) throws {
    if format.isOursAlone {
      // A user's own file at our name reads as no hooks, so Add offers to write over it.
      if ourFileContents(file) == nil { try AgentHookFile.backUp(file) }
      try AgentHookFile.writeWhole(snippet(helper: helper), to: file)
    } else {
      let settings = try AgentHookFile.read(file)
      guard hooksSection(settings) != nil else {
        throw UnexpectedHookSectionShape(file: file, section: sectionKey)
      }
      if let event = eventsOfUnexpectedShape(in: settings).first {
        throw UnexpectedHookEntriesShape(file: file, section: sectionKey, event: event)
      }
      try AgentHookFile.write(replacingOurs(in: settings, helper: helper), to: file)
    }
  }

  /// A file of ours is deleted, and one that turns out not to be ours is
  /// left where it is: the name is ours, but the file on disk decides.
  public func remove(from file: URL) throws {
    guard FileManager.default.fileExists(atPath: file.path) else { return }
    if format.isOursAlone {
      guard ourFileContents(file) != nil else { return }
      try FileManager.default.removeItem(at: file)
    } else {
      // Nothing of ours in it: the write would sort its keys, re-indent it and
      // leave a backup beside it, all for an edit that changes nothing.
      let settings = try AgentHookFile.read(file)
      guard holdsAnyOfOurHooks(settings) else { return }
      try AgentHookFile.write(removing(from: settings), to: file)
    }
  }

  /// A file that is ours alone, `nil` where it is absent or names no helper.
  func ourFileContents(_ file: URL) -> String? {
    guard let contents = try? String(contentsOf: file, encoding: .utf8),
      contents.contains(Paths.helperName)
    else { return nil }
    return contents
  }
}
