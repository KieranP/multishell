import MultishellCore
import SwiftUI

/// The field the tree is filtered by, hidden until asked for. It takes
/// the keyboard as it appears, so the magnifier is one click.
struct SidebarFilterField: View {
  @Binding var text: String
  let isFiltering: Bool
  let theme: Theme
  let metrics: UIMetrics
  /// Filter Projects asking again while the field is up.
  let focusRequests: Int
  let close: () -> Void

  @FocusState private var isFocused: Bool

  var body: some View {
    HStack(spacing: 6) {
      PanelTextField(
        text: $text,
        prompt: t("sidebar.filter"),
        fontSize: metrics.secondary,
        palette: theme.projectsPanel,
        metrics: metrics,
        isFocused: $isFocused,
        dismiss: close,
      )
      // A turn later: focus does not take on a field the hierarchy has not
      // installed yet.
      .task { isFocused = true }
      .onChange(of: focusRequests) { isFocused = true }
      if isFiltering {
        ClearFieldButton(
          help: t("sidebar.clear-filter"),
          palette: theme.projectsPanel,
          metrics: metrics,
        ) {
          text = ""
          isFocused = true
        }
      }
    }
    .fieldWell(
      palette: theme.projectsPanel,
      metrics: metrics,
      listSideInset: UIMetrics.sidebarListSideInset,
    )
  }
}
