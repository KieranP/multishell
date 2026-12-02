import MultishellCore

/// A file or All changes tab bar's arrows, stepping its view from change to change.
extension AppModel {
  /// Queued, a second click possibly landing before the view takes the first.
  public func stepToChange(_ direction: CycleDirection, in id: FileTab.ID) {
    guard !isRenderedFileTab(id) else { return }
    changeStepRequests[id, default: []].append(direction)
  }

  /// The view's, as its selection or scroll moves: where the arrows can go.
  public func noteChangeSteps(_ steps: ChangeSteps, of id: FileTab.ID) {
    setIfChanged(\.fileTabChangeSteps[id], steps)
  }

  /// No step either way until the tab's view has said where it is, nor on a rendered
  /// page, which draws no changes.
  public func changeSteps(of id: FileTab.ID) -> ChangeSteps {
    isRenderedFileTab(id) ? .neitherWay : fileTabChangeSteps[id] ?? .neitherWay
  }

  /// The view's, as it boxes a change or lets go of one, for the view rebuilt
  /// after a hidden tab dropped it; nothing redraws for it.
  public func noteSteppedChangeAnchor(_ anchor: ChangeAnchor?, of id: FileTab.ID) {
    fileTabSteppedChangeAnchors[id] = anchor
  }

  public func steppedChangeAnchor(of id: FileTab.ID) -> ChangeAnchor? {
    fileTabSteppedChangeAnchors[id]
  }

  /// The view's, as it updates: each step once, in the order asked. Read first,
  /// as a removal of nothing still redraws every file and All changes tab.
  public func takeChangeStepRequests(_ id: FileTab.ID) -> [CycleDirection] {
    guard changeStepRequests[id] != nil else { return [] }
    return changeStepRequests.removeValue(forKey: id) ?? []
  }

  /// A hidden tab's view goes, and the next one says afresh where its arrows
  /// lead; a step queued for a view that never drew would jump the next one.
  func forgetChangeSteps(of id: FileTab.ID) {
    if fileTabChangeSteps[id] != nil { fileTabChangeSteps[id] = nil }
    if changeStepRequests[id] != nil { changeStepRequests[id] = nil }
  }
}
