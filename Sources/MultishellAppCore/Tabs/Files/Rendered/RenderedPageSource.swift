import MultishellCore

/// What a rendered page is drawn from, so an update reloads it only when one changed.
public struct RenderedPageSource: Equatable {
  public let kind: RenderedFileKind
  public let rows: FileTabRows
  public let theme: Theme
  public let font: FileFont

  public init(kind: RenderedFileKind, rows: FileTabRows, theme: Theme, font: FileFont) {
    self.kind = kind
    self.rows = rows
    self.theme = theme
    self.font = font
  }

  /// Rows re-read with new marks, staged or diffed against another base, are the same page.
  public static func == (lhs: Self, rhs: Self) -> Bool {
    lhs.kind == rhs.kind && lhs.theme == rhs.theme && lhs.font == rhs.font
      && lhs.rows.holdsSameTextOnDisk(as: rhs.rows)
  }
}
