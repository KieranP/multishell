import Foundation
import MultishellCore
import MultishellGitKit

/// Keeping each file tab's rows or image current with its file and its git; see
/// Docs/design/files/file-tabs.md.
extension AppModel {
  var imageRule: ImageRule {
    let platform = self.platform
    return ImageRule(
      opensAsImage: { platform.opensAsImage(named: $0) },
      pixelSize: { platform.imagePixelSize(of: $0) },
    )
  }

  /// A shown tab reads again once the burst settles; a hidden one is owed a
  /// read for when shown, but a deletion strikes its title at once.
  func noteFileTabChanged(_ id: FileTab.ID) {
    guard workspace.fileTab(id) != nil else { return }
    if isTabShown(id), platform.isWorkspaceWindowVisible {
      scheduleFileTabRead(id)
      return
    }
    fileTabReadLog.owe(id)
    strikeIfGoneOrBack(id)
  }

  /// The tabs a new algorithm, scope or base reaches, read afresh; `releasingDots`
  /// where it can move a hidden tab's dot, which then follows the new reads.
  func noteFileTabsChanged(releasingDots: Bool, where isReached: (FileTab) -> Bool) {
    for tab in workspace.fileTabs where isReached(tab) {
      if releasingDots, let reading = fileTabReadings[tab.id], case .released = reading.content {
        fileTabReadings[tab.id] = FileTabReading(
          content: .releasedFollowingStatus,
          isFileGone: reading.isFileGone,
        )
      }
      fileTabReadLog.forgetPace(of: tab.id)
      // One waiting out the old pace would show the old diff until then.
      pendingFileTabReads.removeValue(forKey: tab.id)?.cancel()
      noteFileTabChanged(tab.id)
    }
  }

  /// The tabs on screen that hold nothing to show, or were owed a read while hidden.
  func readShownFileTabs() {
    guard platform.isWorkspaceWindowVisible, let worktree = worktreeIDInView else { return }
    for group in workspace.groups(in: worktree) {
      guard let id = group.shownTabID, workspace.fileTab(id) != nil,
        !holdsContent(id) || fileTabReadLog.owed.contains(id)
      else { continue }
      // A first read running already is enough; a change owed meanwhile is not.
      guard !fileTabReadLog.isReading(id) else {
        if fileTabReadLog.owed.contains(id) { fileTabReadLog.askAgain(id) }
        continue
      }
      // A tab coming into view holding nothing is read now, not at its pace.
      let isWaitedFor = !holdsContent(id)
      scheduleFileTabRead(id, atOnce: isWaitedFor)
    }
  }

  /// Its reading in hand, rows, image or notice: read, and not let go since it was hidden.
  func holdsContent(_ id: FileTab.ID) -> Bool {
    fileTabReadings[id].map { !$0.content.isReleased } ?? false
  }

  func holdsImage(_ id: FileTab.ID) -> Bool {
    fileTabReadings[id]?.image != nil
  }

  func drawsNoRows(_ id: FileTab.ID) -> Bool {
    fileTabReadings[id]?.content.drawsNoRows ?? false
  }

  /// A read waiting on its settle or pace, or running.
  func isFileTabReadUnderWay(_ id: FileTab.ID) -> Bool {
    pendingFileTabReads[id] != nil || fileTabReadLog.isReading(id)
  }

  /// A hidden tab keeps its dot and strike, and a gone file's rows or copy on
  /// disk, the last it showed; see files/file-tabs.md. Its waiting read is owed instead.
  func releaseHiddenFileTabs() {
    for tab in workspace.fileTabs where !isTabShown(tab.id) {
      forgetChangeSteps(of: tab.id)
      setIfChanged(\.renderedTexts[tab.id], nil)
      if let task = pendingFileTabReads.removeValue(forKey: tab.id) {
        task.cancel()
        fileTabReadLog.owe(tab.id)
      }
      guard let reading = fileTabReadings[tab.id], reading.isLetGoWhenHidden,
        !fileTabReadLog.isReading(tab.id)
      else { continue }
      let released = FileTabContent.released(changeKind: changeKind(of: tab))
      fileTabReadings[tab.id] = FileTabReading(content: released, isFileGone: reading.isFileGone)
    }
  }

  /// One read per tab at a time, after the settle and once its pace allows, or
  /// `atOnce`; a change during a read is read again after it.
  private func scheduleFileTabRead(_ id: FileTab.ID, atOnce: Bool = false) {
    guard pendingFileTabReads[id] == nil else { return }
    pendingFileTabReads[id] = pacedTabRead(atOnce: atOnce) { model in
      model.fileTabReadLog.nextDue(id)
    } read: { model in
      model.pendingFileTabReads[id] = nil
      await model.readFileTab(id)
    }
  }

  func readFileTab(_ id: FileTab.ID) async {
    guard let coordinator, let tab = workspace.fileTab(id),
      let worktree = workspace.worktree(tab.worktreeID)
    else { return }
    guard !fileTabReadLog.isReading(id) else {
      fileTabReadLog.askAgain(id)
      return
    }
    fileTabReadLog.begin(id)
    let started = ContinuousClock.now
    let base = fileTabBase(in: tab.worktreeID)
    let reading = await FileTabReader.read(
      path: tab.path,
      in: worktree.folder,
      git: coordinator.git,
      diffAlgorithm: workspace.diffAlgorithm,
      since: base,
      previous: fileTabReadings[id],
      imageRule: imageRule,
    )
    let isSuperseded = fileTabReadLog.isSuperseded(id)
    let readsAgain = fileTabReadLog.finish(id, cost: started.duration(to: .now))
    guard workspace.fileTab(id) != nil else { return }
    guard !isSuperseded else {
      if isTabShown(id) { scheduleFileTabRead(id) } else { fileTabReadLog.owe(id) }
      return
    }
    let previous = fileTabReadings[id]?.content
    // An unchanged reading has nothing new to anchor to, and a 1 MiB file is a long search.
    let isNewReading = setIfChanged(\.fileTabReadings[id], reading)
    if isNewReading, case .text(let rows) = reading.content, !reading.isFileGone {
      reanchorReviewComments(
        onFile: tab.path,
        in: tab.worktreeID,
        to: rows.lines,
        readUnder: Self.fileTabScope(readingSince: base),
      )
      reanchorReviewComposer(
        in: id,
        onFile: tab.path,
        to: rows.lines,
        readUnder: Self.fileTabScope(readingSince: base),
      )
    }
    // A find opened before an image read has no bar to draw, nor any lines; a
    // field that had the keyboard hands it back, as closing the bar does.
    let fieldHadKeyboard = findFieldTargetID == id
    if reading.image != nil, dismissFind(in: id) {
      if findFieldRequests.contains(id) { findFieldRequests.remove(id) }
      if fieldHadKeyboard { fileTabFocusRequest = id }
    }
    if isNewReading { followRendering(of: tab, readAfter: previous) }
    // Hidden while it ran, its rows or image would wait for the next reconcile.
    releaseHiddenFileTabs()
    rerunFileFind(in: id)
    if readsAgain {
      if isTabShown(id) { scheduleFileTabRead(id) } else { fileTabReadLog.owe(id) }
    }
    // Hidden meanwhile, its file may have gone since this read looked.
    if fileTabReadLog.owed.contains(id) { strikeIfGoneOrBack(id) }
  }

  /// A hidden tab's title follows its file both ways, read since launch or
  /// not; the `lstat` runs off the main actor, a dead mount able to hold it.
  private func strikeIfGoneOrBack(_ id: FileTab.ID) {
    guard let tab = workspace.fileTab(id), let worktree = workspace.worktree(tab.worktreeID)
    else { return }
    let url = worktree.folder.appending(path: tab.path)
    Task { @MainActor [weak self] in
      // A folder in its place is gone too, as the read and git take it.
      let isGone = await runOnDispatch { FileSignature.of(url)?.isFolder ?? true }
      guard let self, workspace.fileTab(id) != nil else { return }
      let current = fileTabReadings[id]
      guard isGone != (current?.isFileGone ?? false) else { return }
      let content: FileTabContent =
        switch current?.content {
        case let content? where isGone: content.lastOnDisk() ?? content
        case let content?: content
        case nil: .missing
        }
      // A file back on a hidden or released tab lets go of what was kept, its dot
      // following the status: that is no diff of what came back.
      let isBackUnread = !isGone && (!isTabShown(id) || content.isReleased)
      let kept = isBackUnread ? FileTabContent.releasedFollowingStatus : content
      setIfChanged(\.fileTabReadings[id], FileTabReading(content: kept, isFileGone: isGone))
      rerunFileFind(in: id)
    }
  }

  /// The view's, once it has coloured a read's rows, which paces the next.
  public func noteFileTabHighlighted(_ id: FileTab.ID, cost: Duration) {
    fileTabReadLog.noteHighlightCost(cost, of: id)
  }

  /// A closed tab's rows, reads, selection, scroll and requests go with it, the All
  /// changes tab sharing all but the read, scroll and anchor tables. Run from the reconcile.
  func pruneFileTabs() {
    let open = Set(workspace.fileTabs.map(\.id) + workspace.allChangesTabs.map(\.id))
    setIfChanged(\.fileTabReadings, fileTabReadings.filter { open.contains($0.key) })
    for (id, task) in pendingFileTabReads where !open.contains(id) {
      task.cancel()
      pendingFileTabReads[id] = nil
    }
    fileTabReadLog.keep(only: open)
    fileTabSelections = fileTabSelections.filter { open.contains($0.key) }
    fileTabScrolls = fileTabScrolls.filter { open.contains($0.key) }
    fileFindsShown = fileFindsShown.filter { open.contains($0.key) }
    setIfChanged(\.renderedTexts, renderedTexts.filter { open.contains($0.key) })
    lastRenderedFileTabIDs.formIntersection(open)
    renderedScrolls = renderedScrolls.filter { open.contains($0.key) }
    fileFindMatchRequests = fileFindMatchRequests.filter { open.contains($0.key) }
    fileTabSteppedChangeAnchors = fileTabSteppedChangeAnchors.filter { open.contains($0.key) }
    if let request = fileTabFocusRequest, !open.contains(request) { fileTabFocusRequest = nil }
    setIfChanged(\.changeStepRequests, changeStepRequests.filter { open.contains($0.key) })
    setIfChanged(\.fileTabChangeSteps, fileTabChangeSteps.filter { open.contains($0.key) })
    reviewCardRevealRequests = reviewCardRevealRequests.filter { open.contains($0.key) }
    setIfChanged(\.reviewComposers, reviewComposers.filter { open.contains($0.key) })
    reviewDrafts = reviewDrafts.filter { open.contains($0.key) }
    reviewComposerKeyboardRequests.formIntersection(open)
  }
}
