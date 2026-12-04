extension String {
  /// `offset`, or the unit after it where it would cut a surrogate pair in two
  /// and leave half a character.
  public func scalarBoundary(atOrAfterUTF16Offset offset: Int) -> Int {
    let units = utf16
    guard offset < units.count else { return units.count }
    let index = units.index(units.startIndex, offsetBy: offset)
    return UTF16.isTrailSurrogate(units[index]) ? offset + 1 : offset
  }

  /// The text over `range` in UTF-16 units; empty where it would split a character.
  public func utf16Slice(_ range: Range<Int>) -> String {
    String(utf16.dropFirst(range.lowerBound).prefix(range.count)) ?? ""
  }
}
