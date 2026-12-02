extension String {
  private static func isWordScalar(_ scalar: Unicode.Scalar) -> Bool {
    switch scalar.properties.generalCategory {
    case .decimalNumber, .nonspacingMark, .spacingMark, .enclosingMark: true
    default: scalar == "_" || scalar.properties.isAlphabetic
    }
  }

  /// Whether no letter, digit, mark or `_` touches either end of `range`, in UTF-16
  /// units. git's `-w` asks the bytes alone, so `caf` matched inside `café`.
  func isWholeWord(utf16Range range: Range<Int>) -> Bool {
    let scalars = unicodeScalars
    let start = Self.Index(utf16Offset: range.lowerBound, in: self)
    let end = Self.Index(utf16Offset: range.upperBound, in: self)
    let before = start > scalars.startIndex ? scalars[scalars.index(before: start)] : nil
    let after = end < scalars.endIndex ? scalars[end] : nil
    return !(before.map(Self.isWordScalar) ?? false) && !(after.map(Self.isWordScalar) ?? false)
  }
}
