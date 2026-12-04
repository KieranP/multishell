extension QuickSwitcherItem {
  /// The title whole, then with its branch cut as the sidebar cuts one, `…/leaf`
  /// and the leaf alone; see worktrees/sidebar.md. The row truncates the last.
  public var titleForms: [QuickSwitcherTitle] {
    let whole = QuickSwitcherTitle(text: title, matchedOffsets: titleOffsets)
    let characters = Array(title)
    guard let branchSpan, branchSpan.upperBound <= characters.count else { return [whole] }
    let parts = BranchNameParts(String(characters[branchSpan]))
    let prefix = branchSpan.lowerBound..<(branchSpan.lowerBound + parts.prefix.count)
    guard !prefix.isEmpty, prefix.count + parts.leaf.count == branchSpan.count else {
      return [whole]
    }
    return [
      whole,
      form(replacing: prefix, with: .elidedPathStart, in: characters),
      form(replacing: prefix, with: "", in: characters),
    ]
  }

  private func form(
    replacing prefix: Range<Int>,
    with replacement: String,
    in characters: [Character],
  ) -> QuickSwitcherTitle {
    let text =
      String(characters[..<prefix.lowerBound]) + replacement
      + String(characters[prefix.upperBound...])
    let shift = replacement.count - prefix.count
    // The prefix's last characters the replacement still draws, the `/` of `…/`.
    let keptTail = zip(replacement.reversed(), characters[prefix].reversed()).prefix { $0 == $1 }
      .count
    let offsets = titleOffsets.compactMap { offset -> Int? in
      if offset < prefix.lowerBound { return offset }
      if offset >= prefix.upperBound { return offset + shift }
      let fromEnd = prefix.upperBound - offset
      return fromEnd <= keptTail ? prefix.lowerBound + replacement.count - fromEnd : nil
    }
    return QuickSwitcherTitle(text: text, matchedOffsets: Set(offsets))
  }
}
