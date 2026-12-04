import MultishellCore

/// A Markdown or SVG tab's Source / Rendered switch; see Docs/design/files/rendered-tabs.md.
extension AppModel {
  /// Only where a Markdown or SVG file has text on disk: a notice, a hidden tab's let-go
  /// rows or a deleted file's removed lines have nothing to render.
  func offersRenderingSwitch(for tab: FileTab) -> Bool {
    guard RenderedFileKind(path: tab.path) != nil,
      case .text(let rows) = fileTabReadings[tab.id]?.content
    else { return false }
    return rows.holdsTextOnDisk
  }

  /// One offering the switch, or a hidden one that will once its rows are read again; a gone
  /// file's come back removed, with nothing to render.
  private func isRedrawnBySwitch(_ tab: FileTab) -> Bool {
    guard RenderedFileKind(path: tab.path) != nil, let reading = fileTabReadings[tab.id] else {
      return false
    }
    return reading.content.isReleased && !reading.isFileGone || offersRenderingSwitch(for: tab)
  }

  /// The chosen rendering, but Source where the bar offers no switch.
  public func rendering(of tab: FileTab) -> FileTabRendering {
    offersRenderingSwitch(for: tab) ? workspace.fileTabRendering : .source
  }

  /// The tab draws its file as a page, none of its changes: no split, steps or counts.
  public func isRendered(_ tab: FileTab) -> Bool {
    renderedKind(of: tab) != nil
  }

  func isRenderedFileTab(_ id: FileTab.ID) -> Bool {
    guard case .file(let tab) = workspace.workspaceTab(id) else { return false }
    return isRendered(tab)
  }

  /// What the tab draws as a page, `nil` where it draws its rows.
  public func renderedKind(of tab: FileTab) -> RenderedFileKind? {
    rendering(of: tab) == .rendered ? RenderedFileKind(path: tab.path) : nil
  }

  /// Kept for every tab. A tab switched drops what the other view noted or was asked,
  /// and starts a find over: a source offset means nothing in the page.
  public func setFileTabRendering(_ rendering: FileTabRendering) {
    guard workspace.fileTabRendering != rendering else { return }
    let switched = workspace.fileTabs.filter(isRedrawnBySwitch)
    store.setFileTabRendering(rendering)
    for tab in switched {
      noteLastRendered(tab.id, rendering == .rendered)
      setIfChanged(\.reviewCardRevealRequests[tab.id], nil)
      startOver(tab)
    }
  }

  /// A read drawn the other way from the tab's last starts it over as a switch does, but
  /// keeps a comment's reveal for Source rows; new text on a page waits for its report.
  func followRendering(of tab: FileTab, readAfter previous: FileTabContent?) {
    guard holdsContent(tab.id) else { return }
    let isPage = isRendered(tab)
    guard isPage == lastRenderedFileTabIDs.contains(tab.id) else {
      noteLastRendered(tab.id, isPage)
      if isPage { setIfChanged(\.reviewCardRevealRequests[tab.id], nil) }
      startOver(tab)
      return
    }
    guard isPage, case .text(let before)? = previous,
      case .text(let after)? = fileTabReadings[tab.id]?.content,
      !after.holdsSameTextOnDisk(as: before)
    else { return }
    setIfChanged(\.renderedTexts[tab.id], nil)
  }

  private func noteLastRendered(_ id: FileTab.ID, _ isPage: Bool) {
    if isPage { lastRenderedFileTabIDs.insert(id) } else { lastRenderedFileTabIDs.remove(id) }
  }

  private func startOver(_ tab: FileTab) {
    setIfChanged(\.renderedTexts[tab.id], nil)
    fileTabSelections[tab.id] = nil
    if findBarTargetIDs.contains(tab.id) {
      runFileFind(for: findText(of: tab.id), in: tab.id)
    }
  }
}
