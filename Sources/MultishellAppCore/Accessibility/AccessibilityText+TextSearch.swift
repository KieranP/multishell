import MultishellCore

/// What a screen reader says of a Search page row: the file and its count, or
/// the line and its text.
extension AccessibilityText {
  public static func textSearchFile(_ row: TextSearchFileRow) -> String {
    var parts = [t("spoken.file", row.name)]
    if let folder = row.folder { parts.append(t("spoken.in-folder", folder)) }
    parts.append(disclosure(isExpanded: !row.isCollapsed))
    parts.append(t("text-search.match-count", row.matchCount))
    return parts.joined(separator: ", ")
  }

  public static func textSearchHit(_ row: TextSearchHitRow) -> String {
    t("spoken.line-text", row.id.line, row.text)
  }
}
