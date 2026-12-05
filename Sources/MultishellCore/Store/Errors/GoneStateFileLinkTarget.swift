import Foundation

/// A link on the state file's path stopped resolving after launch read it: its folder
/// moved or its volume went. Nothing is saved until the target is back.
public struct GoneStateFileLinkTarget: Error {
  public let link: URL
  public let target: URL
}
