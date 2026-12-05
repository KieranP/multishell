import AppKit
import MultishellAppCore
import MultishellCore
import OSLog

/// A `TerminalHost` backed by libghostty, which owns the pty, renderer and
/// config. Three config layers; see Docs/design/terminals/engine-and-config.md.
@MainActor
final class GhosttyTerminalHost: NSObject, TerminalSurfaceHost {
  private static let bundleDirectories =
    Bundle.main.executableURL.flatMap(HelperHandOver.bundleDirectories(of:))
  /// Each OSC 7501 report as it lands, for `multishell debug log --follow`.
  private static let programStatusLog = Logger(
    subsystem: AppBundle.identifier,
    category: "program-status",
  )

  weak var delegate: (any TerminalHostDelegate)?

  private let lazyRuntime: LazyGhosttyRuntime
  private let linkClicks = GhosttyLinkClicks()
  private var views: [TerminalSession.ID: GhosttySurfaceView] = [:]
  /// Laid over each surface's environment: a test empties what would have the bash
  /// libghostty starts a command in read the developer's startup files.
  private let environmentOverrides: [String: String]

  var liveSessionIDs: Set<TerminalSession.ID> { Set(views.keys) }

  init(
    lazyRuntime: LazyGhosttyRuntime = LazyGhosttyRuntime(),
    environmentOverrides: [String: String] = [:],
  ) {
    self.lazyRuntime = lazyRuntime
    self.environmentOverrides = environmentOverrides
    super.init()
  }

  func open(_ session: TerminalSession) throws {
    guard views[session.id] == nil else { return }
    let view = GhosttySurfaceView(runtime: lazyRuntime.runtime, launch: launch(of: session))
    guard view.surface != nil else { throw TerminalUnavailable() }
    connect(view, to: session.id)
    views[session.id] = view
  }

  func launch(of session: TerminalSession) -> GhosttySurfaceLaunch {
    GhosttySurfaceLaunch(
      workingDirectory: session.workingDirectory.path,
      environment: SessionEnvironment.variables(
        for: session,
        socket: Paths.socketFile,
        bundle: Self.bundleDirectories,
      ).merging(environmentOverrides) { _, override in override },
      command: EngineCommandLine.of(session),
    )
  }

  private func connect(_ view: GhosttySurfaceView, to id: TerminalSession.ID) {
    view.onRetitle = { [weak self] title in
      self.map { $0.delegate?.terminalHost($0, didRetitle: id, to: title) }
    }
    view.onBell = { [weak self] in
      self.map { $0.delegate?.terminalHost($0, didSeeActivityIn: id) }
    }
    view.onCommandFinish = { [weak self] exitCode in
      self.map { host in
        host.delegate?.terminalHost(
          host,
          didFinishCommandIn: id,
          exitCode: exitCode.flatMap { Int32(exactly: $0) },
        )
      }
    }
    view.onProgramStatus = { [weak self, weak view] status in
      let pid = view?.foregroundPID
      Self.programStatusLog.debug(
        "\(id, privacy: .public) \(status.logLine, privacy: .public) pid=\(pid ?? 0)"
      )
      self.map { host in
        host.delegate?.terminalHost(host, didReceive: status, from: pid, in: id)
      }
    }
    view.onSearchCount = { [weak self] count in
      self.map { $0.delegate?.terminalHost($0, didCount: count, in: id) }
    }
    view.onExit = { [weak self] in self.map { $0.delegate?.terminalHost($0, didExit: id) } }
    view.onCloseRequest = { [weak self] in
      self.map { $0.delegate?.terminalHost($0, didAskToClose: id) }
    }
    view.onFocus = { [weak self] in self?.surfaceFocused(id) }
    view.onLinkClick = { [weak self] click in
      self?.linkClicks.judge(click) { opening in self?.followLink(opening, clickedIn: id) }
    }
    view.textForPastedFiles = { [weak self] urls in
      self.flatMap { $0.delegate?.terminalHost($0, textForPastedFiles: urls, in: id) }
    }
  }

  /// A text file goes to the delegate, whose editor setting decides where.
  private func followLink(_ opening: GhosttyLinkRule.Opening?, clickedIn id: TerminalSession.ID) {
    guard views[id] != nil else { return }
    switch opening {
    case .inDefaultApplication(let url):
      NSWorkspace.shared.open(url)

    case .inEditor(let file):
      delegate?.terminalHost(self, didAskToEdit: file, in: id)

    case nil:
      NSSound.beep()
    }
  }

  /// The surface lives on until the next turn, and a report queued for it
  /// would name a session the delegate has already closed.
  private func disconnect(_ view: GhosttySurfaceView) {
    view.onRetitle = nil
    view.onBell = nil
    view.onCommandFinish = nil
    view.onProgramStatus = nil
    view.onSearchCount = nil
    view.onExit = nil
    view.onCloseRequest = nil
    view.onFocus = nil
    view.onLinkClick = nil
    view.textForPastedFiles = nil
  }

  func close(_ id: TerminalSession.ID) {
    guard let view = views.removeValue(forKey: id) else { return }
    disconnect(view)
    view.removeFromSuperview()
    // Next turn: this can run inside libghostty's own close callback.
    DispatchQueue.main.async { view.freeSurface() }
  }

  func view(for id: TerminalSession.ID) -> NSView? {
    views[id]
  }

  func processHint(of id: TerminalSession.ID) -> TerminalProcessHint? {
    guard let view = views[id] else { return nil }
    return TerminalProcessHint(terminalPath: view.terminalPath, foregroundPID: view.foregroundPID)
  }

  func terminalMemory(of id: TerminalSession.ID) -> UInt64? {
    views[id]?.terminalMemory
  }

  func text(of id: TerminalSession.ID, includingScrollback: Bool) -> String? {
    views[id]?.text(includingScrollback: includingScrollback)
  }

  func selectionText(of id: TerminalSession.ID) -> String? {
    views[id]?.selectionText()
  }

  /// From the content view's top left, as `window size` measures the window.
  func frame(of id: TerminalSession.ID) -> CGRect? {
    guard let view = views[id], let content = view.window?.contentView else { return nil }
    var frame = view.convert(view.bounds, to: content)
    if !content.isFlipped { frame.origin.y = content.bounds.height - frame.maxY }
    return frame
  }

  /// Only once in a window: a pane out of view has never drawn there.
  func screenshot(of id: TerminalSession.ID) -> Data? {
    guard let view = views[id], view.window != nil else { return nil }
    return ViewScreenshot.png(of: view)
  }

  /// libghostty frames this as a paste itself. `false` for empty text or no
  /// surface, which a session with no shell running has none of.
  @discardableResult
  func paste(_ text: String, into id: TerminalSession.ID) -> Bool {
    guard !text.isEmpty, let view = views[id] else { return false }
    return view.typeAsPaste(text)
  }

  func type(_ text: String, pressingReturn: Bool, into id: TerminalSession.ID) -> Bool {
    views[id]?.typeAsKeys(text, pressingReturn: pressingReturn) ?? false
  }

  func press(_ keys: [ControlKey], in id: TerminalSession.ID) -> Bool {
    views[id]?.press(keys) ?? false
  }

  func focus(_ id: TerminalSession.ID) {
    views[id]?.takeFirstResponder()
  }

  func search(_ step: TerminalSearch, in id: TerminalSession.ID) -> Bool {
    views[id]?.performBindingAction(GhosttySearchActions.action(for: step)) ?? false
  }

  func apply(_ theme: Theme, appearance: Appearance, unbinding keys: [KeyCombination]) {
    lazyRuntime.apply(theme, appearance: appearance, unbinding: keys)
  }

  /// A turn later, and only while still true: a frame raises this inside
  /// SwiftUI's own update, where a store write is undefined behaviour.
  private func surfaceFocused(_ id: TerminalSession.ID) {
    Task { @MainActor [weak self] in
      guard let self, views[id]?.isFirstResponder == true else { return }
      delegate?.terminalHost(self, didFocus: id)
    }
  }
}
