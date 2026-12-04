/// A row of the Search page: a file, or one of its matching lines under it.
public enum TextSearchRow: Identifiable, Equatable, Sendable {
  case file(TextSearchFileRow)
  case hit(TextSearchHitRow)

  public var id: TextSearchRowID {
    switch self {
    case .file(let row): .file(row.path)
    case .hit(let row): .hit(row.id)
    }
  }
}
