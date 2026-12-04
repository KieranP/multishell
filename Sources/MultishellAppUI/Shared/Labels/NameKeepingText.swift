import MultishellAppCore
import SwiftUI

/// Wrapping text whose names, joined by `unbrokenAtSlashesAndHyphens`, each keep
/// to one line where one fits them, and else break at their slashes and hyphens.
struct NameKeepingText: View {
  private let text: String

  var body: some View {
    // Ideally as wide as its widest name, so ViewThatFits takes it while that fits.
    ViewThatFits(in: .horizontal) {
      ZStack {
        ForEach(text.unbrokenNames, id: \.self) { name in
          Text(name).fixedSize().hidden()
        }
        Text(text).frame(idealWidth: 0)
      }
      Text(text.allowingBreaksInNames)
    }
  }

  init(_ text: String) {
    self.text = text
  }
}
