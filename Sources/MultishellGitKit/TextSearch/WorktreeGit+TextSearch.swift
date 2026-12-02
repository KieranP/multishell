import Foundation
import MultishellCore
import MultishellProcess
import Synchronization

extension WorktreeGit {
  /// Only a match coloured, so the parser finds each one's range; the user's own
  /// settings kept from adding a column or full names, or refusing `--untracked`.
  private static let textSearchConfiguration = [
    "color.grep.column": "",
    "color.grep.context": "",
    "color.grep.filename": "",
    "color.grep.function": "",
    "color.grep.linenumber": "",
    "color.grep.match": "reverse",
    "color.grep.selected": "",
    "color.grep.separator": "",
    "grep.column": "false",
    "grep.fullName": "false",
    "submodule.recurse": "false",
  ]

  /// An app opened from Finder has no locale, and git's C locale folds no case
  /// past ASCII and splits a character at a `.`; English keeps git's messages English.
  private static let textSearchEnvironment = ["LC_ALL": "en_US.UTF-8"]

  /// What both greps share, up to the `--` before the paths.
  private static func grepOptions(for query: TextSearchQuery) -> [String] {
    var options = ["-I", "-n", "--null", "--color=always"]
    options.append(query.isRegularExpression ? "-E" : "-F")
    if !query.matchesCase { options.append("-i") }
    if query.matchesWholeWord { options.append("-w") }
    return options + ["-e", query.text, "--"]
  }

  /// Files git tracks or would add, then those forced in; git stops past `matchLimit`
  /// or once the iteration ends. See Docs/design/files/project-search.md.
  public func searchText(
    _ query: TextSearchQuery,
    in directory: URL,
    stoppingAfter matchLimit: Int,
  ) -> AsyncThrowingStream<[TextSearchFileHits], any Error> {
    // git splits a pattern at each newline and finds either part; no line holds one.
    guard !query.text.unicodeScalars.contains("\n") else {
      return AsyncThrowingStream { $0.finish() }
    }
    let git = self
    let options = Self.grepOptions(for: query)
    return AsyncThrowingStream { continuation in
      let grepStopper = ProcessStopper()
      let listingStopper = ProcessStopper()
      let run = Task {
        do {
          // Not `async let`, which a failing grep would wait out before saying why.
          let forcedIn = Task {
            await git.forcedInFiles(
              matching: query.pathspecs,
              in: directory,
              stopper: listingStopper,
            )
          }
          var handed = try await git.grep(
            ["--no-optional-locks", "grep", "--untracked"] + options + query.pathspecs,
            matchingWholeWords: query.matchesWholeWord,
            stoppingAfter: matchLimit,
            in: directory,
            stopper: grepStopper,
            to: continuation,
          )
          for paths in await forcedIn.value.chunked(into: Self.pathsPerCommand)
          where !grepStopper.isStopRequested {
            handed += try await git.grep(
              ["--no-optional-locks", "--literal-pathspecs", "grep"] + options + paths,
              matchingWholeWords: query.matchesWholeWord,
              stoppingAfter: matchLimit - handed,
              in: directory,
              stopper: grepStopper,
              to: continuation,
            )
          }
          continuation.finish()
        } catch {
          continuation.finish(throwing: error)
        }
      }
      continuation.onTermination = { _ in
        grepStopper.stop()
        listingStopper.stop()
        run.cancel()
      }
    }
  }

  /// One grep's files handed to `continuation` as git finds them, and their match
  /// count. Stopped once past the limit, so the reader's cut says the list is capped.
  private func grep(
    _ arguments: [String],
    matchingWholeWords matchesWholeWord: Bool,
    stoppingAfter matchLimit: Int,
    in directory: URL,
    stopper: ProcessStopper,
    to continuation: AsyncThrowingStream<[TextSearchFileHits], any Error>.Continuation,
  ) async throws -> Int {
    let parser = Mutex(TextSearchOutputParser(matchesWholeWord: matchesWholeWord))
    let handed = Mutex(0)
    let outcome = try await runner.stream(
      arguments,
      in: directory,
      configuration: Self.textSearchConfiguration,
      environment: Self.textSearchEnvironment,
      stopper: stopper,
    ) { chunk in
      let files = parser.withLock { $0.feed(chunk) }
      guard !files.isEmpty else { return }
      continuation.yield(files)
      let total = handed.withLock { count in
        count += files.reduce(0) { $0 + $1.matchCount }
        return count
      }
      if total > matchLimit { stopper.stop() }
    }
    let last = parser.withLock { $0.finish() }
    if !last.isEmpty { continuation.yield(last) }
    // Exit 1 is "nothing matched", an answer like any other.
    guard outcome.status <= 1 || outcome.stopReason != nil else {
      throw TextSearchFailure(
        message: outcome.standardError.trimmingCharacters(in: .whitespacesAndNewlines),
        status: outcome.status,
      )
    }
    return handed.withLock { $0 } + last.reduce(0) { $0 + $1.matchCount }
  }
}
