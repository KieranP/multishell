import AppKit
import MultishellAppCore
import MultishellCore

/// A highlight role's colour, from the theme's `file` section.
extension Theme {
  func color(for role: HighlightRole) -> NSColor {
    switch role {
    case .added: addedLineMark
    case .attribute: fileRGB(.attribute).nsColor
    case .changed: interfaceRGB(.changed, in: .git).nsColor
    case .comment: fileRGB(.comment).nsColor
    case .function: fileRGB(.function).nsColor
    case .keyword: fileRGB(.keyword).nsColor
    case .number: fileRGB(.number).nsColor
    case .plain: fileText
    case .punctuation: fileRGB(.punctuation).nsColor
    case .removed: removedLineMark
    case .string: fileRGB(.string).nsColor
    case .type: fileRGB(.type).nsColor
    }
  }
}
