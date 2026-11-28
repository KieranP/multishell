import Foundation

/// A split the command line asks for: a shell, an agent, or a command beside
/// the pane named, else the focused pane of the tab named, else of the tab in view.
public struct SplitPaneOrder: Codable, Equatable, Sendable {
  public let axis: SplitAxis
  public let tabID: UUID?
  public let paneID: UUID?
  public let agentID: String?
  public let task: String?
  /// Run through the login shell, a shell taking over when it quits.
  public let command: [String]?

  public init(
    axis: SplitAxis,
    tabID: UUID? = nil,
    paneID: UUID? = nil,
    agentID: String? = nil,
    task: String? = nil,
    command: [String]? = nil,
  ) {
    self.axis = axis
    self.tabID = tabID
    self.paneID = paneID
    self.agentID = agentID
    self.task = task
    self.command = command
  }
}
