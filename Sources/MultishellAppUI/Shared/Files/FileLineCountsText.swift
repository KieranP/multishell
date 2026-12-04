import MultishellAppCore
import MultishellCore
import SwiftUI

/// `+N −M` in the badge's colours, a zero side left out but in a footer,
/// which keeps both as the badge does; see files/panel.md.
struct FileLineCountsText: View {
  let counts: FileLineCounts
  let theme: Theme
  let size: Double
  let showsZeroSides: Bool
  /// Both sides in one colour, where what is counted is not drawn.
  var fadedColor: Color?

  var body: some View {
    HStack(spacing: 5) {
      if showsZeroSides || counts.showsInsertions {
        Text(t("status.insertions", LineCountText.shown(counts.insertions))).foregroundStyle(
          fadedColor ?? theme.insertionsColor
        )
      }
      if showsZeroSides || counts.showsDeletions {
        Text(t("status.deletions", LineCountText.shown(counts.deletions))).foregroundStyle(
          fadedColor ?? theme.deletionsColor
        )
      }
    }
    .font(.system(size: size, design: .monospaced))
    .fixedSize()
  }
}
