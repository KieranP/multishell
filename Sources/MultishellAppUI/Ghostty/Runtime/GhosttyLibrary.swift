import Foundation
import GhosttyKit

/// libghostty's process-wide setup, which any config or app needs first.
enum GhosttyLibrary {
  private static let initialized: Void = {
    // Overwritten, or an app launched from a Ghostty shell takes that Ghostty's
    // resources. Not in a test process: it has no terminfo, and setenv races its shell threads.
    if Bundle.main.bundleURL.pathExtension == "app", let resources = Bundle.main.resourceURL {
      setenv("GHOSTTY_RESOURCES_DIR", resources.appendingPathComponent("ghostty").path, 1)
    }
    // A count of 0 keeps Ghostty's CLI actions off the app's arguments; argv only
    // fills a parameter the header now marks non-null.
    let result = ghostty_init(0, CommandLine.unsafeArgv)
    precondition(result == GHOSTTY_SUCCESS, "libghostty failed to initialise")
  }()

  static func initialize() {
    _ = initialized
  }
}
