import Foundation

/// Claude Code's hooks from captured runs, trimmed to the fields read, and each
/// worker's `meta.json`; see Docs/develop/tests/conventions.md.
enum ClaudeHookCapture {
  static let fanOut = payloads("fan-out")
  static let killsAndChains = payloads("kills-and-chains")
  static let killedParent = payloads("killed-parent")
  static let killedMiddle = payloads("killed-middle")
  static let mainInterrupted = payloads("main-interrupted")
  static let ctrlCEndsBackgroundWork = payloads("ctrl-c-ends-background-work")
  static let clearWithWorkerOut = payloads("clear-with-worker-out")
  static let interruptAndMoveToBackground = payloads("interrupt-and-move-to-background")
  static let backgroundShellsEnd = payloads("background-shells-end")

  static let workerMetadata: [String: String] = {
    let data = try! Data(contentsOf: fixture("worker-metadata.json"))
    let objects = try! JSONSerialization.jsonObject(with: data) as! [String: Any]
    return objects.mapValues { object in
      String(decoding: try! JSONSerialization.data(withJSONObject: object), as: UTF8.self)
    }
  }()

  /// The hooks alone, as a pane no OSC 7501 report holds reads them.
  static func hooks(_ payloads: [String]) -> [String] {
    payloads.filter { !$0.contains("osc7501") }
  }

  private static func payloads(_ name: String) -> [String] {
    let text = try! String(contentsOf: fixture("\(name).jsonl"), encoding: .utf8)
    return text.split(separator: "\n").map(String.init)
  }

  private static func fixture(_ file: String) -> URL {
    Bundle.module.resourceURL!.appendingPathComponent("Fixtures/ClaudeHookCaptures/\(file)")
  }
}
