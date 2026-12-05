import Foundation

@testable import MultishellAppCore
@testable import MultishellProcess

extension AppModel {
  /// A login environment of `home`'s own, in place of running the developer's login shell.
  func useScratchLoginEnvironment(home: URL) {
    let path = home.appendingPathComponent("bin").path
    captureLoginEnvironment = {
      LoginShellEnvironment(
        variables: ["PATH": path, "HOME": home.path],
        source: .loginShell(URL(fileURLWithPath: "/bin/zsh")),
      )
    }
  }
}
