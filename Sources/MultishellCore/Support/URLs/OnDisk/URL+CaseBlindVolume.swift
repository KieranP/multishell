import Foundation

extension URL {
  /// Whether names on this path's volume match ignoring case, macOS's default;
  /// a volume that will not say is taken as the default.
  public var isOnCaseBlindVolume: Bool {
    (try? resourceValues(forKeys: [.volumeSupportsCaseSensitiveNamesKey]))?
      .volumeSupportsCaseSensitiveNames != true
  }
}
