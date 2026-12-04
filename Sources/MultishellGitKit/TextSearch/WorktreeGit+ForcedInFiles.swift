import Foundation
import MultishellProcess

extension WorktreeGit {
  /// Tracked files the ignore rules match, put in with `git add -f`, which
  /// `grep --untracked` passes over; see Docs/design/files/project-search.md.
  func forcedInFiles(
    matching pathspecs: [String],
    in directory: URL,
    stopper: ProcessStopper,
  ) async -> [String] {
    let arguments = ["ls-files", "-z", "--cached", "--ignored", "--exclude-standard", "--"]
    // A pathspec git refuses fails the search's own grep, which says why.
    guard
      let output = try? await runner.run(arguments + pathspecs, in: directory, stopper: stopper)
    else { return [] }
    return output.split(separator: "\0").map(String.init)
  }
}
