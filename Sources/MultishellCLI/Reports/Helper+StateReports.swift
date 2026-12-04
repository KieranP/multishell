import Foundation
import MultishellCore

extension Helper {
  /// The subcommand OpenCode's plugin, the shell scripts and a user's own
  /// hooks run to report a state.
  static let stateName = "state"
  static let stateList = SessionState.allCases.map(\.rawValue).joined(separator: ", ")

  private static let stateOptionNames: Set<String> = [
    "session", "cwd", "pid", "message", "agent", "subagent", "subagent-phase", "subagent-type",
    "new-turn", "shell", "resumes", "subagent-wakes", "subagent-parent", "out",
  ]
  private static let workerDetailOptionNames = [
    "subagent-phase", "subagent-type", "subagent-wakes", "subagent-parent",
  ]

  static func runState(
    _ arguments: ArraySlice<String>,
    environment: [String: String],
  ) throws -> Int32 {
    guard let name = arguments.first, let state = SessionState(rawValue: name) else {
      throw UsageError(
        "state needs one of: \(stateList)",
        topic: stateName,
      )
    }
    let options = try CommandOptions(
      arguments.dropFirst(),
      valued: stateOptionNames,
      topic: stateName,
    )
    let report = SessionStateReport(
      state: state,
      sessionID: sessionID(
        from: options["session"] ?? environment[SessionEnvironment.paneIDVariable]
      ),
      workingDirectory: options["cwd"] ?? worktreePath(in: environment)
        ?? FileManager.default.currentDirectoryPath,
      pid: try options.int32("pid") ?? reportingPID(in: environment),
      message: options["message"],
      agentID: options["agent"],
      isFromShellIntegration: options.onlyIfTrue("shell"),
      worker: try workerReport(from: options),
      startsTurn: options.onlyIfTrue("new-turn"),
      resumesAfterWorkers: options.onlyIfTrue("resumes"),
      workersOut: options["out"].map { list in
        list.split(separator: ",").map { WorkerReport(id: String($0), phase: .working) }
      },
    )
    do {
      try send(report, environment: environment)
      return 0
    } catch {
      printError("could not reach Multishell: \(error)")
      return 1
    }
  }

  private static func workerReport(from options: CommandOptions) throws -> WorkerReport? {
    guard let id = options["subagent"] else {
      if let orphan = workerDetailOptionNames.first(where: { options[$0] != nil }) {
        throw UsageError("--\(orphan) needs --subagent", topic: stateName)
      }
      return nil
    }
    guard let phase = options["subagent-phase"].flatMap(WorkerReport.Phase.init(rawValue:))
    else {
      throw UsageError(
        "--subagent needs --subagent-phase, one of: "
          + WorkerReport.Phase.allCases.map(\.rawValue).joined(separator: ", "),
        topic: stateName,
      )
    }
    return WorkerReport(
      id: id,
      phase: phase,
      type: options["subagent-type"],
      wakesAgent: options.onlyIfFalse("subagent-wakes"),
      parentID: options["subagent-parent"],
    )
  }
}
