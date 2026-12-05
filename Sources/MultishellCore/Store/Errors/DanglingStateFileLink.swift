import Foundation

/// The state file, or a folder it is in, is a link to one not there, on a volume not
/// mounted or a branch without it. Nothing is saved through it while it dangles.
public struct DanglingStateFileLink: Error {
  public let link: URL
  public let target: URL
}
