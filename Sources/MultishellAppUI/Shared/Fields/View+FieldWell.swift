import MultishellCore
import SwiftUI

extension View {
  func fieldWell(palette: AreaPalette, metrics: UIMetrics, listSideInset: Double) -> some View {
    modifier(FieldWellModifier(palette: palette, metrics: metrics, listSideInset: listSideInset))
  }
}
