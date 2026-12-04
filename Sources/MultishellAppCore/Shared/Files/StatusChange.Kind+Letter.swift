import MultishellCore
import MultishellGitKit

/// The M, A or D an All changes header and a Files panel row draw for a change.
extension StatusChange.Kind {
  public var letter: String {
    switch self {
    case .added: t("file.letter-added")
    case .deleted: t("file.letter-deleted")
    case .modified: t("file.letter-modified")
    }
  }
}
