import AppKit
import MultishellAppCore
import MultishellCore

/// A highlight role's colour, from the theme's `file` section.
extension Theme {
  func color(for role: HighlightRole) -> NSColor {
    highlightRGB(for: role).nsColor
  }
}
