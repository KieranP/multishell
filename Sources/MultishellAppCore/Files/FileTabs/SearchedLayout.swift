/// What find searched in a tab, kept across a change to carry its selection by line: a
/// file's text, the All changes tab's files end to end, or a rendered page's text.
enum SearchedLayout {
  case allChanges(AllChangesDocument)
  case fileText(DiffDisplayText)
  case renderedText(String)

  var string: String {
    switch self {
    case .allChanges(let document): document.text.string
    case .fileText(let text): text.string
    case .renderedText(let text): text
    }
  }

  /// Each file of the All changes tab is its own text view, which a range
  /// running on into the next file's would overrun.
  func isWithinOneFile(_ range: Range<Int>) -> Bool {
    switch self {
    case .allChanges(let document): document.isWithinOneFile(range)
    case .fileText, .renderedText: true
    }
  }

  func rangeOnSameLine(_ range: Range<Int>, from previous: Self) -> Range<Int>? {
    switch (self, previous) {
    case (.allChanges(let document), .allChanges(let previousDocument)):
      document.rangeOnSameLine(range, from: previousDocument)

    case (.fileText(let text), .fileText(let previousText)):
      text.rangeOnSameLine(range, from: previousText)

    case (.renderedText(let text), .renderedText(let previousText)):
      text == previousText ? range : nil

    case (.allChanges, _), (.fileText, _), (.renderedText, _):
      nil
    }
  }
}
