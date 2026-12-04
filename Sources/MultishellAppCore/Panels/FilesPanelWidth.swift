import MultishellCore

/// How wide the Files panel may be dragged in a detail area of a given width,
/// from its left edge.
public enum FilesPanelWidth {
  /// The header's six page glyphs and its toggle take 242 pt; narrower, it
  /// spills over the panel's edge and hides the handle.
  static let minimum = 250.0
  /// Where a machine that has never moved the edge starts, and where a
  /// double-click on a page that lists no files puts it back.
  public static let initial = 280.0

  /// Half the detail area at most, so a narrower window never leaves the tabs
  /// less; one too narrow keeps the panel's minimum. See files/panel.md.
  public static func range(inDetailOfWidth width: Double) -> ClosedRange<Double> {
    minimum...max(minimum, width / 2)
  }

  /// Dragged by its left edge, so a drag to the left widens it.
  public static func dragged(
    from start: Double,
    by translation: Double,
    in range: ClosedRange<Double>,
  ) -> Double {
    (start.clamped(to: range) - translation).clamped(to: range)
  }
}
