import SwiftUI

/// The Search page's glyph, a lens and handle in the strokes of Files and Changes.
struct MagnifyingGlassShape: Shape {
  func path(in rect: CGRect) -> Path {
    let grid = GlyphGrid(fitting: rect)
    var path = Path()
    let centre = grid.point(7, 7)
    path.addEllipse(
      in: CGRect(
        x: centre.x - 4.75 * grid.unit,
        y: centre.y - 4.75 * grid.unit,
        width: 9.5 * grid.unit,
        height: 9.5 * grid.unit,
      )
    )
    path.move(to: grid.point(10.5, 10.5))
    path.addLine(to: grid.point(14, 14))
    return path
  }
}
