import Foundation

/// A linked checkout belonging to a `Project`. Identity is the folder, these
/// being rediscovered from `git worktree list` on every refresh.
public struct Worktree: Identifiable, Codable, Hashable, Sendable {
  /// `id` is not written: it is derived from `folder`.
  enum CodingKeys: String, CodingKey {
    case folder = "path"
    case projectID, head, branch, isPrimary, isLocked, isInitializing, isBare, createdAt
  }

  /// Normalised by `URL.normalizedDirectory` in both initialisers; see `Project`.
  public let folder: URL
  /// `folder.path`, stored: reading it decodes the URL, 220 ns, and the sidebar
  /// and the board compare ids hundreds of times a render.
  public let id: String
  public internal(set) var projectID: Project.ID
  public internal(set) var head: String
  public internal(set) var branch: String?
  public internal(set) var isPrimary: Bool
  public internal(set) var isLocked: Bool
  /// git's own mark on a worktree `git worktree add` is still checking out,
  /// wherever that add was run.
  public var isInitializing: Bool
  /// The repository itself in a bare layout: listed first by git, with no
  /// checkout to show a status for.
  public internal(set) var isBare: Bool
  /// When the directory was made, git recording no creation time. `nil` for
  /// a copied directory or a filesystem with no birth time, sorted last.
  public var createdAt: Date?

  /// The branch, the short SHA when detached, or the folder for a bare
  /// repository, which has neither.
  public var name: String {
    if isBare { return folder.lastPathComponent }
    return branch ?? head.abbreviatedCommit
  }
  public var isDetached: Bool { branch == nil && !isBare }
  /// What the menu offers Remove on and the coordinator agrees to take: the
  /// main worktree is the repository itself, and a bare one has no checkout.
  public var isRemovable: Bool { !isPrimary && !isBare }
  /// The main worktree is the project's own row, so it is never hidden.
  public var isHideable: Bool { !isPrimary }

  /// Synthesized decoding would keep whatever URL was written, so the
  /// directory normalisation from `init` is applied here too.
  public init(from decoder: any Decoder) throws {
    let container = try decoder.container(keyedBy: CodingKeys.self)
    self.folder = try container.decode(URL.self, forKey: .folder).normalizedDirectory
    self.id = self.folder.path
    self.projectID = try container.decode(Project.ID.self, forKey: .projectID)
    self.head = try container.decode(String.self, forKey: .head, or: "")
    self.branch = try container.decodeIfPresent(String.self, forKey: .branch)
    self.isPrimary = try container.decode(Bool.self, forKey: .isPrimary, or: false)
    self.isLocked = try container.decode(Bool.self, forKey: .isLocked, or: false)
    self.isInitializing = try container.decode(Bool.self, forKey: .isInitializing, or: false)
    self.isBare = try container.decode(Bool.self, forKey: .isBare, or: false)
    // Tolerated: a date in a shape a newer build wrote costs the date, not
    // the worktree and the tabs saved under it.
    self.createdAt = container.decodeTolerantly(Date.self, forKey: .createdAt)
  }

  public init(
    folder: URL,
    projectID: Project.ID,
    head: String,
    branch: String? = nil,
    isPrimary: Bool = false,
    isLocked: Bool = false,
    isInitializing: Bool = false,
    isBare: Bool = false,
    createdAt: Date? = nil,
  ) {
    self.folder = folder.normalizedDirectory
    self.id = self.folder.path
    self.projectID = projectID
    self.head = head
    self.branch = branch
    self.isPrimary = isPrimary
    self.isLocked = isLocked
    self.isInitializing = isInitializing
    self.isBare = isBare
    self.createdAt = createdAt
  }
}
