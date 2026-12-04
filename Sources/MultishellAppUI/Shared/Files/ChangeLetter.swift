import MultishellAppCore
import MultishellCore
import MultishellGitKit
import SwiftUI

/// A changed file's M, A or D on a square, as an All changes header and a Files
/// panel row both draw it.
struct ChangeLetter: View {
  private static let cornerRadius: Double = 4

  let kind: StatusChange.Kind
  /// A shade off what the square sits on.
  let fill: Color
  let theme: Theme
  let metrics: UIMetrics

  var body: some View {
    Text(kind.letter)
      .font(metrics.font(size: metrics.badge, weight: .bold))
      .foregroundStyle(theme.color(for: kind))
      .frame(width: metrics.changeLetterSide, height: metrics.changeLetterSide)
      .background(fill, in: .rect(cornerRadius: Self.cornerRadius))
  }
}
