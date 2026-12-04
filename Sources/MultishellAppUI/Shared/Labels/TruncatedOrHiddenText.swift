import SwiftUI

/// One line drawn whole, truncated down to `floor` points, or not at all; see
/// Docs/design/appearance/window-chrome.md. Font, colour and truncation mode are the caller's.
struct TruncatedOrHiddenText: View {
  private let text: String
  private let floor: Double
  /// Room around the text, kept only while some of it is drawn, so a caller's
  /// gap goes with it.
  private let insets: EdgeInsets

  var body: some View {
    // Whole where it fits; else its ideal width is the floor, so ViewThatFits keeps it down to that.
    ViewThatFits(in: .horizontal) {
      label.fixedSize()
      label.frame(minWidth: floor, idealWidth: floor, alignment: .leading)
      Color.clear.frame(width: 0, height: 0)
    }
  }

  private var label: some View {
    Text(text)
      .lineLimit(1)
      .padding(insets)
  }

  init(_ text: String, floor: Double, insets: EdgeInsets = EdgeInsets()) {
    self.text = text
    self.floor = floor
    self.insets = insets
  }
}
