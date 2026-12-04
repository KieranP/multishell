import MultishellAppCore
import MultishellCore
import SwiftUI

/// Source, the file's text with its changes; Rendered, the file as GitHub draws it. One
/// choice for every Markdown and SVG tab.
struct FileTabRenderingSwitch: View {
  /// The switch's choices, which a file tab's view menu lists too.
  static var options: [(title: String, value: FileTabRendering)] {
    [(t("file.source"), .source), (t("file.rendered"), .rendered)]
  }

  let model: AppModel
  let selection: Binding<FileTabRendering>
  let palette: AreaPalette

  var body: some View {
    SegmentedSwitch(
      label: t("file.rendering"),
      options: Self.options,
      selection: selection,
      palette: palette,
      metrics: model.metrics,
    )
  }

  static func selection(in model: AppModel, for tab: FileTab) -> Binding<FileTabRendering> {
    Binding(get: { model.rendering(of: tab) }, set: { model.setFileTabRendering($0) })
  }
}
