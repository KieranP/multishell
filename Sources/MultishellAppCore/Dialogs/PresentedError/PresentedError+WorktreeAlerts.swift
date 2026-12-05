import Foundation
import MultishellCore
import MultishellGitKit

extension PresentedError {
  /// What git or the Trash refused about a worktree or a branch.
  static func worktreeAlert(_ error: any Error) -> Alert? {
    switch error {
    case let failure as BranchDeletionFailure:
      return (t("error.branch-not-deleted", failure.branch), describe(failure.underlying))

    case let failure as TrashFailure:
      return (t("error.trash-refused"), pathAndCause(failure.checkout, failure.underlying))

    case let failure as WorktreeRecordRemovalFailure:
      return (t("error.forget-refused"), pathAndCause(failure.checkout, failure.underlying))

    case let failure as WorktreePathTaken:
      return (
        t("error.not-the-checkout-title"),
        t("error.not-the-checkout-message", failure.checkout.path),
      )

    case let invalid as InvalidBranchName:
      return (t("error.invalid-branch-title"), t("branch-name.invalid", invalid.branch))

    case let taken as BranchNameTaken:
      let message =
        taken.isTheNameItself
        ? t("branch-name.exists", taken.existing)
        : t("branch-name.clashes", taken.branch, taken.existing)
      return (t("error.invalid-branch-title"), message)

    case let notRemovable as WorktreeNotRemovable:
      return (
        t("error.not-a-worktree-title"), t("worktree.not-removable", notRemovable.checkout.path),
      )

    case let holding as WorktreeHoldsOtherWork:
      let message =
        switch holding.work {
        case .worktree(let inner):
          t("error.holds-worktree-message", holding.checkout.path, inner.path)

        case .submodules: t("error.holds-submodules-message", holding.checkout.path)
        }
      return (t("error.holds-other-work-title"), message)

    case is GitUnavailable:
      return (t("error.git-not-found-title"), t("error.git-not-found-message"))

    default:
      return nil
    }
  }

  private static func pathAndCause(_ folder: URL, _ underlying: any Error) -> String {
    "\(folder.path)\n\n\(describe(underlying))"
  }
}
