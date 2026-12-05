import Foundation

@testable import MultishellProcess

extension Scratch {
  /// Runnable but named for no shell, so the app runs `/bin/sh -c` in its place, which
  /// reads no startup files. `Scripts/without-login-shell.sh` gives `$SHELL` the same.
  public static let startupFreeShellPath = "/usr/bin/false"

  /// The startup files a bash `-c` and an interactive sh read, emptied rather than
  /// removed, as each launcher merges its variables over the developer's environment.
  public static let noStartupFileVariables = ["BASH_ENV": "", "ENV": ""]

  /// An exported `HISTFILE` had an interactive bash append each test's commands to the
  /// developer's own. Empty, not absent, as `ProcessRunner` merges it over its own environment.
  public static var shellEnvironment: [String: String] {
    ShellInvocation.historyless(ProcessInfo.processInfo.environment)
      .merging(noStartupFileVariables) { _, empty in empty }
  }

  /// A shell's whole environment: the system PATH, no history file, and a
  /// scratch home, so nothing of the developer's is read or written.
  public static func bareShellEnvironment(home: URL) -> [String: String] {
    ["PATH": "/usr/bin:/bin", "HISTFILE": "", "HOME": home.path]
  }
}
