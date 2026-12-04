import MultishellCore
import SwiftUI

/// The rounded well a panel's field sits in: the sidebar's filter, the Files
/// panel's and the Search page's, inset as the list is to line up with its selection.
struct FieldWellModifier: ViewModifier {
  let palette: AreaPalette
  let metrics: UIMetrics
  let listSideInset: Double

  func body(content: Content) -> some View {
    content
      .padding(.horizontal, UIMetrics.sidebarRowSideInset)
      .frame(height: metrics.fieldWellHeight)
      .background(palette.fill, in: RoundedRectangle(cornerRadius: UIMetrics.rowCornerRadius))
      .padding(.horizontal, listSideInset)
  }
}
