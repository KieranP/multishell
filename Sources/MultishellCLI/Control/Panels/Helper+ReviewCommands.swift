import Foundation
import MultishellCore

extension Helper {
  static func runReview(
    _ arguments: ArraySlice<String>,
    environment: [String: String],
  ) throws
    -> Int32
  {
    let topic = ControlCommand.review.rawValue
    let (words, optionWords) = positionals(arguments.dropFirst())
    switch (arguments.first, words.count) {
    case ("list", 0):
      let options = try CommandOptions(optionWords, valued: ["worktree"], topic: topic)
      let worktree = try worktreeOption(in: options, topic: topic, environment: environment)
      return try ask(.listReviewComments(worktree: worktree), environment: environment)

    case ("add", 3):
      let options = try CommandOptions(
        optionWords,
        valued: ["worktree"],
        flags: ["removed"],
        topic: topic,
      )
      let lines = try reviewLines(words[1], topic: topic)
      let order = ReviewCommentOrder(
        worktreeID: try worktreeOption(in: options, topic: topic, environment: environment),
        path: words[0],
        side: options.has("removed") ? .committed : .onDisk,
        lines: lines,
        text: words[2],
      )
      let request = ControlRequest.addReviewComment(order)
      // A tab just opened may still be reading its rows, as for `tabs step`.
      return try askOnceRead(request, of: nil, environment: environment)

    case ("send", 0):
      let options = try CommandOptions(optionWords, valued: ["worktree", "to"], topic: topic)
      let recipient = try recipientOption(in: options, topic: topic)
      let request = ControlRequest.sendReview(
        worktree: try worktreeOption(
          in: options,
          topic: topic,
          environment: environment,
          sendingTo: recipient,
        ),
        to: recipient,
      )
      return try ask(request, environment: environment)

    case ("clear", 0):
      let options = try CommandOptions(
        optionWords,
        valued: ["worktree"],
        flags: ["sent"],
        topic: topic,
      )
      let request = ControlRequest.clearReviewComments(
        worktree: try worktreeOption(in: options, topic: topic, environment: environment),
        sentOnly: options.has("sent"),
      )
      return try ask(request, environment: environment)

    default:
      throw UsageError(
        "review needs: list, add PATH LINES TEXT, send or clear",
        topic: topic,
      )
    }
  }

  /// `806` or `806-810`, numbers from 1 with the first no later than the last.
  private static func reviewLines(_ text: String, topic: String) throws -> ClosedRange<Int> {
    let parts = text.split(separator: "-", omittingEmptySubsequences: false).map { Int($0) }
    guard (1...2).contains(parts.count), let first = parts.first ?? nil,
      let last = parts.last ?? nil, first >= 1, first <= last
    else {
      throw UsageError("not lines: \(text); give one number or FIRST-LAST", topic: topic)
    }
    return first...last
  }
}
