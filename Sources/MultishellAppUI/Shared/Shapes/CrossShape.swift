import SwiftUI

/// A cross, a little inside the grid's guides as it only ever stands alone. A
/// 16-unit square, scaled.
struct CrossShape: Shape {
  func path(in rect: CGRect) -> Path {
    let grid = GlyphGrid(fitting: rect)
    var path = Path()
    path.move(to: grid.point(4, 4))
    path.addLine(to: grid.point(12, 12))
    path.move(to: grid.point(12, 4))
    path.addLine(to: grid.point(4, 12))
    return path
  }
}
