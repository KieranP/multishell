import GhosttyKit

@testable import MultishellAppUI

extension GhosttyLoadedConfig {
  /// An enum key as libghostty settled it, by its value's name; `nil` for a
  /// key it does not have.
  func choice(_ key: String) -> String? {
    var value: UnsafePointer<CChar>?
    let found = key.withCStringAndLength { ghostty_config_get(config, &value, $0, $1) }
    guard found, let value else { return nil }
    return String(cString: value)
  }
}
