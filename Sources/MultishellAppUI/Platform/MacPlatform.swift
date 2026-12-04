import AppKit
import MultishellAppCore
import UniformTypeIdentifiers
import os

/// `Platform` on AppKit: the one place the model's needs meet the Mac.
@MainActor
final class MacPlatform: Platform {
  /// The workspace window, so window-scoped commands can tell whether they
  /// were issued there or in a settings window. Set by `WindowAccessor`.
  weak var workspaceWindow: NSWindow? {
    didSet {
      guard workspaceWindow !== oldValue else { return }
      observeWorkspaceWindowOcclusion()
    }
  }
  var onDidBecomeActive: (@MainActor () -> Void)?
  var onWorkspaceWindowDidBecomeVisible: (@MainActor () -> Void)?
  /// The scenes' own window openers, which only a view can reach; set by
  /// `registeringWindowOpeners` for the command line's `ui show`.
  var openAuxiliaryWindow: ((AuxiliaryWindow) -> Void)?
  /// Whether the menu item of a title can act now, which the model knows.
  var isCommandAvailable: ((String) -> Bool)?
  private let logger = Logger(subsystem: AppBundle.identifier, category: "platform")
  private let signposter = OSSignposter(
    subsystem: AppBundle.identifier,
    category: .pointsOfInterest,
  )
  private var displayFrameLink: DisplayFrameLink?

  private var observers: [any NSObjectProtocol] = []
  private var occlusionObservers: [any NSObjectProtocol] = []

  var isActive: Bool { NSApp?.isActive ?? true }

  /// `NSApp` is nil until an application object exists, which it never does
  /// under `swift test`; no app means no other window can be key.
  var isWorkspaceWindowKey: Bool {
    guard let key = NSApp?.keyWindow else { return true }
    return key === workspaceWindow
  }

  /// No window, as under `swift test`, counts as shown.
  var isWorkspaceWindowVisible: Bool {
    workspaceWindow.map { $0.occlusionState.contains(.visible) } ?? true
  }

  /// Where macOS keeps the permission, spelled as the Settings app's own
  /// path to it.
  var notificationSettingsLocation: String? { t("platform.notification-settings") }

  init() {
    // A turn later, the timing `onDidBecomeActive`'s handler was written against.
    let becameActive: @MainActor @Sendable (MacPlatform) -> Void = { platform in
      Task { @MainActor [weak platform] in platform?.onDidBecomeActive?() }
    }
    observers = NotificationCenter.default.observe(
      [(NSApplication.didBecomeActiveNotification, becameActive)],
      for: self,
    )
  }

  /// Only the workspace window's own changes: any window's, a settings window's
  /// or a popover's, would re-read the shown files and diffs while nothing came back.
  private func observeWorkspaceWindowOcclusion() {
    occlusionObservers.forEach(NotificationCenter.default.removeObserver)
    guard let workspaceWindow else {
      occlusionObservers = []
      return
    }
    let occlusionChanged: @MainActor @Sendable (MacPlatform) -> Void = { platform in
      guard platform.isWorkspaceWindowVisible else { return }
      platform.onWorkspaceWindowDidBecomeVisible?()
    }
    occlusionObservers = NotificationCenter.default.observe(
      [(NSWindow.didChangeOcclusionStateNotification, occlusionChanged)],
      for: self,
      from: workspaceWindow,
    )
  }

  func closeKeyWindow() {
    NSApp.keyWindow?.performClose(nil)
  }

  func beep() {
    NSSound.beep()
  }

  nonisolated func opensAsText(_ file: URL) -> Bool {
    TextFileRule.opensAsText(file)
  }

  nonisolated func opensAsText(named name: String, startingWith bytes: Data) -> Bool {
    TextFileRule.opensAsText(named: name, startingWith: bytes)
  }

  nonisolated func opensAsImage(_ file: URL) -> Bool {
    ImageFileRule.opensAsImage(file)
  }

  nonisolated func opensAsImage(named name: String) -> Bool {
    ImageFileRule.opensAsImage(named: name)
  }

  nonisolated func imagePixelSize(of data: Data) -> ImagePixelSize? {
    ImageFileRule.pixelSize(of: data)
  }

  nonisolated func opensInDefaultApplication(_ file: URL) -> Bool {
    let values = try? file.resourceValues(forKeys: [.contentTypeKey, .isRegularFileKey])
    return values?.isRegularFile == true
      && DefaultApplicationFileRule.opensInDefaultApplication(values?.contentType)
  }

  func openInDefaultApplication(_ file: URL) {
    NSWorkspace.shared.open(file)
  }

  func chooseDirectory(prompt: String) async -> URL? {
    let panel = NSOpenPanel()
    panel.canChooseDirectories = true
    panel.canChooseFiles = false
    panel.allowsMultipleSelection = false
    panel.prompt = prompt
    guard panel.runModal() == .OK else { return nil }
    return panel.url
  }

  func revealInFileBrowser(_ url: URL) {
    NSWorkspace.shared.activateFileViewerSelecting([url])
  }

  func openWebPage(_ url: URL) {
    NSWorkspace.shared.open(url)
  }

  func copyToClipboard(_ text: String) {
    NSPasteboard.general.replaceContents(withText: text)
  }

  nonisolated func moveToTrash(_ url: URL) throws {
    try FileManager.default.trashItem(at: url, resultingItemURL: nil)
  }

  func applicationURL(forIdentifier identifier: String) -> URL? {
    NSWorkspace.shared.urlForApplication(withBundleIdentifier: identifier)
  }

  func open(_ item: URL, withApplication application: URL) async throws {
    _ = try await NSWorkspace.shared.open(
      [item],
      withApplicationAt: application,
      configuration: .init(),
    )
  }

  func plainTextEditorURL() -> URL? {
    NSWorkspace.shared.urlForApplication(toOpen: .plainText)
  }

  /// The Dock tile's badge. An empty label is not the same as none, so a
  /// count of nothing clears it rather than drawing an empty red circle.
  func setBadgeCount(_ count: Int?) {
    NSApp.dockTile.badgeLabel = count.map(String.init)
  }

  func log(_ message: String) {
    logger.notice("\(message, privacy: .public)")
  }

  func hasFontFamily(_ family: String) -> Bool {
    InstalledFonts.lists(family)
  }

  /// Under Points of Interest, where Instruments draws it on the timeline.
  func signpost(_ name: String) {
    signposter.emitEvent("mark", "\(name, privacy: .public)")
  }

  func startDisplayFrameCallbacks(
    _ onFrame: @escaping @MainActor (ContinuousClock.Instant) -> Void
  ) {
    stopDisplayFrameCallbacks()
    let link = DisplayFrameLink(onFrame: onFrame)
    link.start(following: workspaceWindow?.contentView)
    displayFrameLink = link
  }

  func stopDisplayFrameCallbacks() {
    displayFrameLink?.stop()
    displayFrameLink = nil
  }

  /// `terminate` exits inside the call once the delegate agrees, which with
  /// no terminal open yet it does; see Docs/design/state-and-store.md.
  func handOverToRunningInstance() {
    let identifier = Bundle.main.bundleIdentifier ?? AppBundle.identifier
    NSRunningApplication.runningApplications(withBundleIdentifier: identifier)
      .first { $0.processIdentifier != ProcessInfo.processInfo.processIdentifier }?
      .activate()
    NSApp.terminate(nil)
  }

  /// The delegate's confirmation reads `AppModel.asksBeforeQuitting`.
  func quit() {
    NSApp.terminate(nil)
  }
}
