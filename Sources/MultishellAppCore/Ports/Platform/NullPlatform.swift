import Foundation
import MultishellCore

/// A desktop with nothing on it: for tests, and for a headless run.
@MainActor
public final class NullPlatform: Platform {
  public var onDidBecomeActive: (@MainActor () -> Void)?
  public var isActive: Bool { true }
  public var isWorkspaceWindowKey: Bool { true }
  public var isSettingsWindowKey: Bool { false }
  public var isWorkspaceWindowVisible: Bool { true }
  public var isWorkspaceWindowMinimized: Bool { false }
  public var onWorkspaceWindowDidBecomeVisible: (@MainActor () -> Void)?
  public var bundledHelper: URL? { nil }
  public var notificationSettingsLocation: String? { nil }
  public var windows: [PlatformWindow] { [] }
  public var menuItems: [PlatformMenuItem] { [] }
  public var commandMenuItems: [PlatformMenuItem] { [] }
  public var isWorkspaceWindowFullScreen: Bool { false }
  public var workspaceWindowWidth: Double? { nil }

  public init() {}

  public func closeKeyWindow() {}
  public func chooseDirectory(prompt: String) async -> URL? { nil }
  public func revealInFileBrowser(_ url: URL) {}
  public func openWebPage(_ url: URL) {}
  public func copyToClipboard(_ text: String) {}
  public func beep() {}
  nonisolated public func opensAsText(_ file: URL) -> Bool { false }
  nonisolated public func opensAsText(named name: String, startingWith bytes: Data) -> Bool {
    false
  }
  nonisolated public func opensAsImage(_ file: URL) -> Bool { false }
  nonisolated public func opensAsImage(named name: String) -> Bool { false }
  nonisolated public func opensInDefaultApplication(_ file: URL) -> Bool { false }
  public func openInDefaultApplication(_ file: URL) {}
  nonisolated public func imagePixelSize(of data: Data) -> ImagePixelSize? { nil }
  /// No Trash here, so the directory is deleted.
  nonisolated public func moveToTrash(_ url: URL) throws {
    try FileManager.default.removeItem(at: url)
  }
  public func applicationURL(forIdentifier identifier: String) -> URL? { nil }
  public func open(_ item: URL, withApplication application: URL) async throws {}
  public func plainTextEditorURL() -> URL? { nil }
  public func installCommandLineTool() throws {}
  public func setBadgeCount(_ count: Int?) {}
  public func log(_ message: String) {}
  public func handOverToRunningInstance() {}
  public func quit() {}
  public func startDisplayFrameCallbacks(
    _ onFrame: @escaping @MainActor (ContinuousClock.Instant) -> Void
  ) {}
  public func stopDisplayFrameCallbacks() {}
  public func show(_ window: AuxiliaryWindow) {}
  public func close(_ window: AuxiliaryWindow) {}
  public func resizeWorkspaceWindow(width: Double, height: Double) -> Bool { false }
  public func width(of panel: ResizablePanel) -> Double { panel.initialWidth }
  public func setWidth(of panel: ResizablePanel, to width: Double) -> Bool { false }
  public func setWorkspaceWindowFullScreen(_ isOn: Bool) -> Bool { false }
  public func screenshotWorkspaceWindow() -> Data? { nil }
  public func screenshotSettingsWindow() -> Data? { nil }
  public func signpost(_ name: String) {}
  public func performMenuItem(_ path: [String]) -> PlatformMenuOutcome { .notFound }
  public func performMenuItemOnItsTurn(_ path: [String]) async -> PlatformMenuOutcome { .notFound }
  public func chooseMenuItem(_ path: [String]) {}
  public func hasFontFamily(_ family: String) -> Bool { false }
  public func setMenuShortcuts(_ shortcuts: [MenuShortcut]) {}
}
