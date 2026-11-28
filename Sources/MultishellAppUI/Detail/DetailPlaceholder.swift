import MultishellCore
import SwiftUI

/// A detail area with no terminal in it: an icon, a title and a caption,
/// then whatever the caller puts under them.
struct DetailPlaceholder<Icon: View, Footer: View>: View {
  let title: String
  let caption: String
  let theme: Theme
  /// For the UI font's family; the placeholder's sizes are its own.
  let metrics: UIMetrics
  @ViewBuilder let icon: () -> Icon
  @ViewBuilder let footer: () -> Footer

  var body: some View {
    VStack(spacing: 0) {
      icon()
      NameKeepingText(title)
        .font(metrics.font(size: 18, weight: .semibold))
        .foregroundStyle(theme.detail.text)
        // A worktree's name can wrap it, centred as the caption is.
        .multilineTextAlignment(.center)
        .padding(.top, 20)
      Text(caption)
        .font(metrics.font(size: 13))
        .foregroundStyle(theme.detail.textSecondary)
        .multilineTextAlignment(.center)
        .frame(maxWidth: 380)
        .padding(.top, 6)
      footer()
    }
    .padding(48)
    .frame(maxWidth: .infinity, maxHeight: .infinity)
  }
}
