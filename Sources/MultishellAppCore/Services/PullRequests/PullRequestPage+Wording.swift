import MultishellCore

extension PullRequestPage {
  /// `nil` where there is a pull request to show.
  public var emptyText: EmptyPageText? {
    switch self {
    case .noPullRequest(let isPushed):
      EmptyPageText(
        title: t("panel.no-pull-request"),
        detail: isPushed ? t("panel.no-pull-request-pushed") : t("panel.no-pull-request-unpushed"),
      )

    case .notApplicable:
      EmptyPageText(title: t("panel.pull-request-not-applicable"), detail: nil)

    case .notHosted: EmptyPageText(title: t("panel.not-hosted"), detail: nil)

    case .notRead(let problem): EmptyPageText(title: t("panel.not-read"), detail: problem)

    case .pullRequest: nil

    case .trunk: EmptyPageText(title: t("panel.pull-request-trunk"), detail: nil)

    case .turnedOff:
      EmptyPageText(
        title: t("panel.pull-requests-off"),
        detail: t("panel.turned-off-detail"),
      )
    }
  }
}
