import SwiftUI

/// A tapered trash can with two ribs under a handled lid. A 16-unit square,
/// scaled; it shares the pencil's top and foot.
struct TrashShape: Shape {
  func path(in rect: CGRect) -> Path {
    let grid = GlyphGrid(fitting: rect)
    let handleCorner = grid.unit
    let footCorner = 1.4 * grid.unit
    var path = Path()
    path.move(to: grid.point(2.5, 4.5))
    path.addLine(to: grid.point(13.5, 4.5))
    path.move(to: grid.point(6, 4.5))
    path.addArc(
      tangent1End: grid.point(6, 2.5),
      tangent2End: grid.point(10, 2.5),
      radius: handleCorner,
    )
    path.addArc(
      tangent1End: grid.point(10, 2.5),
      tangent2End: grid.point(10, 4.5),
      radius: handleCorner,
    )
    path.addLine(to: grid.point(10, 4.5))
    path.move(to: grid.point(4, 4.5))
    path.addArc(
      tangent1End: grid.point(4.7, 13.5),
      tangent2End: grid.point(11.3, 13.5),
      radius: footCorner,
    )
    path.addArc(
      tangent1End: grid.point(11.3, 13.5),
      tangent2End: grid.point(12, 4.5),
      radius: footCorner,
    )
    path.addLine(to: grid.point(12, 4.5))
    path.move(to: grid.point(6.6, 7))
    path.addLine(to: grid.point(6.6, 11))
    path.move(to: grid.point(9.4, 7))
    path.addLine(to: grid.point(9.4, 11))
    return path
  }
}
