import AppKit
import MultishellAppCore
import MultishellCore
import SwiftUI

/// A file tab's split in SwiftUI, rebuilt on a font change as the unified view
/// is. Find runs on the right side, the file on disk.
struct SplitDiffDocumentRepresentable: NSViewRepresentable {
  /// What the view last drew, so an update redraws only what changed.
  @MainActor
  final class Coordinator {
    var split: SplitDiff?
    var theme: Theme?
    let paintedFindMatches: PaintedFindMatches
    var highlighting: Task<Void, Never>?
    var shownCommittedCards: ShownReviewCards?
    var shownCards: ShownReviewCards?

    init(paintedFindMatches: PaintedFindMatches) {
      self.paintedFindMatches = paintedFindMatches
    }
  }

  let model: AppModel
  let tabID: FileTab.ID
  let path: String
  let split: SplitDiff
  let theme: Theme
  let font: FileFont
  let find: FindMatchesShown

  /// A hidden tab drops its view; its parse's spans would land on nothing.
  static func dismantleNSView(_ view: SplitDiffDocumentView, coordinator: Coordinator) {
    coordinator.highlighting?.cancel()
  }

  func makeNSView(context: Context) -> SplitDiffDocumentView {
    let view = SplitDiffDocumentView(
      geometry: DiffRowGeometry(fontFamily: font.family, fontSize: font.size)
    )
    for side in [view.committed, view.onDisk] {
      side.textView.onFocus = { [weak model] in model?.noteFileTabFocused(tabID) }
    }
    view.onDisk.textView.onSelectionChange = { [weak model] text in
      model?.noteFileTabSelection(text, of: tabID)
    }
    view.onScrolledTo = { [weak model] scroll in model?.noteFileTabScrolled(tabID, to: scroll) }
    view.onStepsCounted = { [weak model] steps in model?.noteChangeSteps(steps, of: tabID) }
    view.onSteppedChangeAnchorChanged = { [weak model] anchor in
      model?.noteSteppedChangeAnchor(anchor, of: tabID)
    }
    for side in [view.committed, view.onDisk] {
      side.onCommentOnLines = { [weak model] lines in
        model?.openReviewComposer(on: lines, ofFile: path, in: tabID)
      }
    }
    if let scroll = model.fileTabScroll(of: tabID) { view.restore(scroll) }
    if let anchor = model.steppedChangeAnchor(of: tabID) { view.restoreSteppedChangeAnchor(anchor) }
    return view
  }

  func updateNSView(_ view: SplitDiffDocumentView, context: Context) {
    let coordinator = context.coordinator
    let textChanged = coordinator.split != split || coordinator.theme != theme
    if textChanged {
      coordinator.split = split
      coordinator.theme = theme
      view.show(split, theme: theme)
      coordinator.highlighting?.cancel()
      coordinator.highlighting = Task { @MainActor [weak view, weak model] in
        var cost = Duration.zero
        let sides = [
          (\SplitDiffDocumentView.committed, split.committed), (\.onDisk, split.onDisk),
        ]
        for (side, text) in sides {
          guard
            let sideCost = await DiffTextView.highlight(
              text,
              path: path,
              theme: theme,
              on: { view?[keyPath: side].textView },
            )
          else { return }
          cost += sideCost
        }
        model?.noteFileTabHighlighted(tabID, cost: cost)
      }
    }
    let shown = coordinator.paintedFindMatches.paint(find, textChanged: textChanged) {
      previous,
      isFirstPaint in
      view.onDisk.textView.showFindMatches(
        find,
        after: previous,
        isFirstPaint: isFirstPaint,
        tint: theme.findMatchTint,
      )
    }
    if let shown {
      model.noteFileFindShown(shown, of: tabID)
    }
    for direction in model.takeChangeStepRequests(tabID) { view.step(toChange: direction) }
    showReviewCards(on: view, coordinator: coordinator)
    view.onDisk.textView.takeKeyboard(ifAskedBy: model, for: tabID)
  }

  /// Each column its own side's cards, the split opening both columns' gaps alike.
  private func showReviewCards(on view: SplitDiffDocumentView, coordinator: Coordinator) {
    guard let tab = model.workspace.fileTab(tabID) else { return }
    let columns:
      [(
        DiffColumn, DiffSide, DiffDisplayText,
        ReferenceWritableKeyPath<Coordinator, ShownReviewCards?>
      )] = [
        (view.committed, .committed, split.committed, \.shownCommittedCards),
        (view.onDisk, .onDisk, split.onDisk, \.shownCards),
      ]
    view.placeReviewCards {
      for (column, side, text, shownPath) in columns {
        column.showReviewCards(
          ShownReviewCards(of: tab, in: text.lines, model: model, theme: theme, side: side),
          replacing: &coordinator[keyPath: shownPath],
          model: model,
          tabID: tabID,
        )
      }
    }
    if let card = model.takeReviewCardReveal(tabID) { view.revealReviewCard(card) }
  }

  func makeCoordinator() -> Coordinator {
    Coordinator(paintedFindMatches: PaintedFindMatches(resuming: model.fileFindShown(of: tabID)))
  }
}
