import AppKit
import MultishellAppCore
import MultishellCore
import SwiftUI
import WebKit

/// A Markdown or SVG tab's page in SwiftUI, drawn by WebKit as GitHub draws the file. A
/// hidden tab drops it; the model keeps its scroll and find.
struct RenderedPageRepresentable: NSViewRepresentable {
  let model: AppModel
  let tab: FileTab
  let source: RenderedPageSource
  let find: FindMatchesShown

  static func dismantleNSView(_ view: RenderedPageView, coordinator: RenderedPageCoordinator) {
    coordinator.cancelBuilding()
    // A view only let go stops no image task, so its remote fetches would run on.
    view.stopLoading()
  }

  func makeNSView(context: Context) -> RenderedPageView {
    let view = RenderedPageView(
      fileImages: RenderedFileSchemeHandler(model: model, worktreeID: tab.worktreeID),
      scrollHandler: context.coordinator,
    )
    view.navigationDelegate = context.coordinator
    view.onFocus = { [weak model, id = tab.id] in model?.noteFileTabFocused(id) }
    return view
  }

  func updateNSView(_ view: RenderedPageView, context: Context) {
    context.coordinator.show(source, on: view)
    context.coordinator.paint(find, on: view)
    view.takeKeyboard(ifAskedBy: model, for: tab.id)
  }

  func makeCoordinator() -> RenderedPageCoordinator {
    RenderedPageCoordinator(model: model, tab: tab)
  }
}
