import MultishellCore

extension CIPage {
  /// `nil` where there is a run to show.
  public var emptyText: EmptyPageText? {
    switch self {
    case .noRuns: EmptyPageText(title: t("panel.no-runs"), detail: nil)

    case .notApplicable: EmptyPageText(title: t("panel.ci-not-applicable"), detail: nil)

    case .notConfigured: EmptyPageText(title: t("panel.ci-not-configured"), detail: nil)

    case .notHosted(let provider):
      EmptyPageText(title: t("services.not-hosted", provider), detail: nil)

    case .notPushed:
      EmptyPageText(title: t("panel.no-runs"), detail: t("panel.not-pushed"))

    case .notRead(let problem): EmptyPageText(title: t("panel.not-read"), detail: problem)

    case .run: nil

    case .turnedOff:
      EmptyPageText(title: t("panel.ci-off"), detail: t("panel.turned-off-detail"))
    }
  }
}
