import Foundation

/// Whether tests that spend seconds sampling past other suites' noise run: CI sets
/// `MULTISHELL_SLOW_TESTS=1`, and a plain `make test` leaves them out.
public enum SlowTests {
  public static let areEnabled =
    ProcessInfo.processInfo.environment["MULTISHELL_SLOW_TESTS"] == "1"
}
