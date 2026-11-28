import Foundation
import MultishellCore

extension Helper {
  /// `nil` outside a pane, or in one the answering app does not hold, as a
  /// debug helper run in a release app's tab is; the app then takes the view's.
  static func callingPane(environment: [String: String]) throws -> CallingPane? {
    guard let id = sessionID(in: environment),
      let worktree = try worktree(ofPane: id, environment: environment)
    else { return nil }
    return CallingPane(paneID: id, worktree: worktree)
  }

  /// `--worktree`'s id, else that of the pane a send goes to, else of the
  /// calling pane, else `nil` for the one in view.
  static func worktreeOption(
    in options: CommandOptions,
    topic: String,
    environment: [String: String],
    sendingTo recipient: UUID? = nil,
  ) throws -> String? {
    if let named = options["worktree"] { return try worktreeID(named, topic: topic) }
    if let recipient { return try worktree(ofPane: recipient, environment: environment) }
    return try callingPane(environment: environment)?.worktree
  }

  /// Where the pane sits now, asked of the app; `nil` where it holds no such pane.
  private static func worktree(
    ofPane id: UUID,
    environment: [String: String],
  ) throws -> String? {
    do {
      let fields = try describedPane(id, environment: environment, timeout: answerTimeout).fields
      return fields["worktree"] as? String
    } catch let refused as ControlRefused {
      guard case .noPane = refused.refusal else { throw refused }
      return nil
    }
  }
}
