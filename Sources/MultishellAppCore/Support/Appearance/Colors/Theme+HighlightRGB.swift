import MultishellCore

/// A highlight role's colour, from the theme's `file` section.
extension Theme {
  public func highlightRGB(for role: HighlightRole) -> RGB {
    switch role {
    case .added: fileRGB(.added)
    case .attribute: fileRGB(.attribute)
    case .changed: interfaceRGB(.changed, in: .git)
    case .comment: fileRGB(.comment)
    case .function: fileRGB(.function)
    case .keyword: fileRGB(.keyword)
    case .number: fileRGB(.number)
    case .plain: fileRGB(.text)
    case .punctuation: fileRGB(.punctuation)
    case .removed: fileRGB(.removed)
    case .string: fileRGB(.string)
    case .type: fileRGB(.type)
    }
  }
}
