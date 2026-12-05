import Foundation

/// Writes the shell-integration files, rewritten each launch so a new build's scripts
/// and agent list take over; see Docs/design/terminals/shell-integration.md.
public enum ShellIntegration {
  public static func write(
    zshDirectory: URL = Paths.zshIntegrationDirectory,
    bashInit: URL = Paths.bashInitFile,
    fishInit: URL = Paths.fishInitFile,
    helper: String = AgentHookCatalogue.helperReference,
  ) throws {
    for (name, contents) in ShellIntegrationScripts.forZsh(helper: helper) {
      try Data(contents.utf8).writeAtomicallyCreatingDirectory(
        to: zshDirectory.appendingPathComponent(name, isDirectory: false)
      )
    }

    try Data(ShellIntegrationScripts.forBash(helper: helper).utf8).writeAtomicallyCreatingDirectory(
      to: bashInit
    )
    try Data(ShellIntegrationScripts.forFish(helper: helper).utf8).writeAtomicallyCreatingDirectory(
      to: fishInit
    )
  }
}
