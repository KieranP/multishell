/// A file tab's rows, and what its bar counts: the counts come from the diff
/// the tab drew, so the bar and the rows cannot disagree.
public struct FileTabRows: Equatable, Sendable {
  /// Built once a read, a file's worth of rows being costly to join.
  public let displayText: DiffDisplayText
  /// The two sides a split shows, `nil` for a file with no line changed.
  let split: SplitDiff?
  /// Only the mode changed: the rows are plain, with a note and no switch.
  public let hasModeChange: Bool
  public let lineCounts: FileLineCounts

  /// Each line whole, a review quoting it and a deleted file keeping it as read.
  var lines: [DiffLine] { displayText.uncutLines }
  public var hasLineChanges: Bool { !lineCounts.isEmpty }
  /// Every row added, or every row removed: a file new or deleted whole, which
  /// Split would show on one side with the other blank.
  var isOneSided: Bool {
    guard let first = lines.first?.kind, first == .added || first == .removed else {
      return false
    }
    return lines.allSatisfy { $0.kind == first }
  }

  /// False where every row is the committed side's, removed: a deleted file's. Read from the
  /// rows as cut, since the bar asks on every redraw and only kinds count.
  var holdsTextOnDisk: Bool { displayText.lines.contains { $0.kind != .removed } }

  /// The file on disk whole, each line uncut: what a rendered tab draws.
  public var textOnDisk: String {
    linesOnDisk.joined(separator: "\n")
  }

  /// Only a line cut for display is joined back whole.
  private var linesOnDisk: some Sequence<String> {
    let text = displayText
    return text.lines.indices.lazy.filter { text.lines[$0].kind != .removed }
      .map(text.uncutText(ofRow:))
  }

  init(lines unmarked: [DiffLine], marksStaging: Bool, hasModeChange: Bool = false) {
    let lines = ChangedPartsMarker.marking(unmarked)
    displayText = DiffDisplayText(lines, marksStaging: marksStaging)
    split =
      lines.contains(where: \.isChange)
      ? SplitDiff(lines, marksStaging: marksStaging, committedDigest: displayText.committedDigest)
      : nil
    self.hasModeChange = hasModeChange
    lineCounts = FileLineCounts(
      insertions: lines.count { $0.kind == .added },
      deletions: lines.count { $0.kind == .removed },
    )
  }

  /// Rows marked afresh, staged or against another base, hold the same text; compared line
  /// by line, as joining a large file's text twice would cost.
  func holdsSameTextOnDisk(as other: Self) -> Bool {
    displayText.lines == other.displayText.lines
      && displayText.cutRemainders == other.displayText.cutRemainders
      || linesOnDisk.elementsEqual(other.linesOnDisk)
  }

  /// The file as it last stood on disk, every change unmarked: what a tab
  /// keeps showing once its file is deleted.
  func lastTextOnDisk() -> Self {
    var number = 0
    return Self(
      lines: lines.filter { $0.kind != .removed }.map { line in
        number += 1
        return DiffLine(kind: .context, oldNumber: nil, newNumber: number, text: line.text)
      },
      marksStaging: displayText.marksStaging,
    )
  }
}
