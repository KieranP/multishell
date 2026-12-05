extension String {
  /// tcsh refuses a line break inside quotes and inside a quoted variable
  /// read alike, so a value a shell line reads goes to every shell as one line.
  var joinedOntoOneLine: String {
    split(whereSeparator: \.isNewline).joined(separator: " ")
  }
}
