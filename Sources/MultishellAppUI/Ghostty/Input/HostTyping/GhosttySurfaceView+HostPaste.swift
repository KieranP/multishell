import GhosttyKit

/// Text the host drops or pastes into a pane from outside it.
extension GhosttySurfaceView {
  /// Typed as a paste, so libghostty brackets it for a program that asked.
  func typeAsPaste(_ text: String) -> Bool {
    guard let surface else { return false }
    // The length runs past any NUL, which Ghostty's paste turns into a space.
    text.withCString { ghostty_surface_text(surface, $0, UInt(text.utf8.count)) }
    return true
  }
}
