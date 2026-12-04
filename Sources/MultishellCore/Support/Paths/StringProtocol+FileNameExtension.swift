extension StringProtocol {
  /// What follows a file name's last dot; `nil` where there is none, or for a dotfile's name.
  public var fileNameExtension: SubSequence? {
    guard let dot = lastIndex(of: "."), dot != startIndex else { return nil }
    return self[index(after: dot)...]
  }
}
