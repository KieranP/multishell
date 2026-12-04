/// The find matches a file tab's view last painted, shared by its text views and its
/// rendered page so each moves the selection by one rule.
@MainActor
public final class PaintedFindMatches {
  private var shown: FindMatchesShown?
  private var hasPainted = false

  /// What the dropped view drew, so only a search or step since moves the selection.
  public init(resuming shown: FileFindShown?) {
    self.shown = shown.map(FindMatchesShown.init)
  }

  /// Paints `find` where it or the text changed, `draw` given what was painted before and
  /// whether this is the first paint; answers what the model should keep, or nil.
  public func paint(
    _ find: FindMatchesShown,
    textChanged: Bool,
    draw: (_ previous: FindMatchesShown?, _ isFirstPaint: Bool) -> Void,
  ) -> FileFindShown? {
    guard textChanged || shown != find else { return nil }
    let previous = shown
    shown = find
    draw(previous, !hasPainted)
    hasPainted = true
    return find.shown
  }
}
