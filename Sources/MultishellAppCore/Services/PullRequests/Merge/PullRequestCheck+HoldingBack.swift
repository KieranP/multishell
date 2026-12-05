import MultishellServices

extension PullRequestCheck {
  /// A required check that failed, or was cancelled once started: GitHub lets
  /// a required check through only on a pass or a skip.
  var failsAsRequired: Bool {
    isRequired && (status == .failed || (status == .cancelled && !isSkipped))
  }
}
