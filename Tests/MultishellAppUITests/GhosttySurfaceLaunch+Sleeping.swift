import Foundation
import TestScratch

@testable import MultishellAppUI

extension GhosttySurfaceLaunch {
  static let sleeping = GhosttySurfaceLaunch(
    workingDirectory: NSTemporaryDirectory(),
    environment: Scratch.noStartupFileVariables,
    command: "/bin/sleep 60",
  )
}
