import Foundation

/// A git repository the user has added to the sidebar. Identity is the folder;
/// see Docs/design/architecture.md.
public struct Project: Identifiable, Codable, Hashable, Sendable {
  /// `sharedSettingsSnapshot` is this run's read of a file, so it is neither written
  /// nor compared: a restored one would trust a file nobody looked at.
  enum CodingKeys: String, CodingKey {
    case folder = "path"
    case isExpanded, settings
  }

  /// Always the normalised form from `URL.normalizedDirectory`, so `id` can
  /// read it directly rather than standardise again on every comparison.
  public let folder: URL
  /// `folder.path`, stored, as `Worktree.id` is.
  public let id: String
  public internal(set) var isExpanded: Bool
  /// The user's own, as the settings forms edit them.
  public var settings: ProjectSettings
  /// What the repository's `.multishell.json` said when last read; see
  /// settings.md.
  public internal(set) var sharedSettingsSnapshot: SharedSettingsSnapshot = .unread

  /// The folder name, less a bare repository's `.git` suffix. One hidden
  /// beside its worktrees takes the name of the folder holding it.
  public var name: String {
    let folderName = folder.lastPathComponent
    let base = folderName.hasSuffix(".git") ? String(folderName.dropLast(4)) : folderName
    if base.isEmpty || base.hasPrefix(".") {
      return folder.deletingLastPathComponent().lastPathComponent
    }
    return base
  }

  init(folder: URL, isExpanded: Bool = true, settings: ProjectSettings = ProjectSettings()) {
    self.folder = folder.normalizedDirectory
    self.id = self.folder.path
    self.isExpanded = isExpanded
    self.settings = settings
  }

  /// Decoded with defaults so state written by an older build still loads
  /// when a setting is added.
  public init(from decoder: any Decoder) throws {
    let container = try decoder.container(keyedBy: CodingKeys.self)
    self.folder = try container.decode(URL.self, forKey: .folder).normalizedDirectory
    self.id = self.folder.path
    self.isExpanded = try container.decode(Bool.self, forKey: .isExpanded, or: true)
    self.settings = try container.decode(
      ProjectSettings.self,
      forKey: .settings,
      or: ProjectSettings(),
    )
  }

  public static func == (a: Self, b: Self) -> Bool {
    a.folder == b.folder && a.isExpanded == b.isExpanded && a.settings == b.settings
  }

  public func hash(into hasher: inout Hasher) {
    hasher.combine(folder)
    hasher.combine(isExpanded)
    hasher.combine(settings)
  }
}
