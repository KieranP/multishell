import Foundation
import TestScratch
import Testing

@testable import MultishellAppCore
@testable import MultishellCore

/// Feeds captured payloads through Claude's hook integration and the session
/// states, as the helper and the app would, noting what each list named.
struct ClaudeHookReplay {
  let directory: URL
  private let claude = AgentHookCatalogue.integration("claude")!
  var states = SessionStates()
  private var lastListedIDs: Set<String> = []
  var launcherByWorkerID: [String: String] = [:]
  private var startedWorkerIDs: Set<String> = []
  private(set) var notes: [SessionNote] = []

  init() throws {
    directory = try Scratch.directory("claude-capture")
    try FileManager.default.createDirectory(
      at: directory.appendingPathComponent("session/subagents"),
      withIntermediateDirectories: true,
    )
  }

  /// Claude writes a worker's metadata just after its first start. A line
  /// holding `osc7501` is a report Claude wrote to its terminal instead.
  mutating func feed(_ line: String, for key: SessionStates.Key) throws {
    let transcript = directory.appendingPathComponent("session.jsonl").path
    let json = line.replacingOccurrences(of: "TRANSCRIPT", with: transcript)
    let object = try #require(
      try JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any]
    )
    if let fields = object["osc7501"] as? [String: String] {
      try feedProgramStatus(fields, for: key)
      return
    }
    let payload = try #require(AgentHookPayload(json: Data(json.utf8)))
    if let report = claude.report(for: payload, sessionID: nil, workingDirectory: nil, pid: nil) {
      if let launched = report.launched, let launcher = object["agent_id"] as? String {
        launcherByWorkerID[launched.id] = launcher
      }
      if let out = report.workersOut { lastListedIDs = Set(out.map(\.id)) }
      if let note = states.apply(report, pid: nil, for: key, isSeen: false) { notes.append(note) }
    }
    let id = object["agent_id"] as? String
    if object["hook_event_name"] as? String == "SubagentStart", let id,
      startedWorkerIDs.insert(id).inserted, let metadata = ClaudeHookCapture.workerMetadata[id]
    {
      try Data(metadata.utf8).write(
        to: directory.appendingPathComponent("session/subagents/agent-\(id).meta.json")
      )
    }
  }

  private mutating func feedProgramStatus(
    _ fields: [String: String],
    for key: SessionStates.Key,
  ) throws {
    let protocolStates: [String: ProgramStatus.State] = [
      "idle": .idle, "working": .working, "done": .done, "blocked": .blocked,
      "failed": .failed, "clear": .clear,
    ]
    let reasons: [String: ProgramStatus.BlockedReason] = [
      "permission": .permission, "question": .question, "auth": .auth,
    ]
    let state = try #require(fields["state"].flatMap { protocolStates[$0] })
    let note = states.apply(
      programStatus: ProgramStatus(
        state: state,
        blockedReason: fields["kind"].flatMap { reasons[$0] },
        recordID: fields["id"],
        app: fields["app"],
      ),
      pid: 42,
      for: key,
      isSeen: false,
      at: Date(timeIntervalSince1970: 0),
    )
    if let note { notes.append(note) }
  }

  /// Expects every worker the last list named on `key`'s roster after event `index`.
  func expectListedWorkersOnRoster(
    of key: SessionStates.Key,
    afterEvent index: Int,
    sourceLocation: SourceLocation = #_sourceLocation,
  ) {
    let onRoster = Set(states.workers(key).map(\.id))
    #expect(
      lastListedIDs.isSubset(of: onRoster),
      "event \(index): listed but missing \(lastListedIDs.subtracting(onRoster))",
      sourceLocation: sourceLocation,
    )
  }

  /// `key`'s workers as the roster draws them: each name indented two spaces per level.
  func drawnWorkers(of key: SessionStates.Key) -> [String] {
    states.workers(key).nested
      .map { "\(String(repeating: "  ", count: $0.depth))\($0.worker.description ?? $0.id)" }
  }
}
