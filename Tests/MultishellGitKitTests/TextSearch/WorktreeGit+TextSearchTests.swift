import Foundation
import MultishellCore
import TestScratch
import TestSupport
import Testing

@testable import MultishellGitKit

@Suite(.serialized)
struct WorktreeGitTextSearchTests {
  private static func search(
    _ query: TextSearchQuery,
    in fixture: RepositoryFixture,
  ) async throws -> [TextSearchFileHits] {
    var files: [TextSearchFileHits] = []
    for try await batch in fixture.git.searchText(
      query,
      in: fixture.project.folder,
      stoppingAfter: .max,
    ) {
      files += batch
    }
    return files
  }

  @Test func searchFindsTrackedAndUntrackedFilesButNotIgnoredOrBinaryOnes() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    try await fixture.commit("files", files: ["b.txt": "marker\n", ".gitignore": "built/\n"])
    try fixture.write("a marker\n", to: "a.txt")
    try fixture.write("marker\n", to: "built/out.txt")
    try Data("marker\0".utf8).write(to: fixture.project.folder.appending(path: "blob.bin"))

    let files = try await Self.search(TextSearchQuery(text: "marker"), in: fixture)

    #expect(files.map(\.path) == ["a.txt", "b.txt"])
    #expect(files.first?.hits.first?.text == "a marker")
    #expect(files.first?.hits.first?.matches == [2..<8])
  }

  @Test func aFileForcedInDespiteTheIgnoreRulesIsSearchedOnce() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    try fixture.write("built/\n*.log\n", to: ".gitignore")
    try fixture.write("marker\n", to: "a.txt")
    try fixture.write("marker\n", to: "built/kept.txt")
    try fixture.write("marker\n", to: "built/skipped.txt")
    try fixture.write("marker\n", to: "kept.log")
    _ = try await fixture.runner.run(
      ["add", "-f", "built/kept.txt", "kept.log"],
      in: fixture.project.folder,
    )

    let files = try await Self.search(TextSearchQuery(text: "marker"), in: fixture)

    #expect(Set(files.map(\.path)) == ["a.txt", "built/kept.txt", "kept.log"])
    #expect(files.count == 3)
  }

  @Test func aFileForcedInOutsideThePathsIsLeftOut() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    try fixture.write("built/\n", to: ".gitignore")
    try fixture.write("marker\n", to: "built/kept.txt")
    try fixture.write("marker\n", to: "src/a.txt")
    _ = try await fixture.runner.run(["add", "-f", "built/kept.txt"], in: fixture.project.folder)

    let files = try await Self.search(TextSearchQuery(text: "marker", paths: "src/"), in: fixture)

    #expect(files.map(\.path) == ["src/a.txt"])
  }

  @Test func theTogglesNarrowWhatMatches() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    try fixture.write("Rate\nrate\nrateLimit\nrate(x)\n", to: "a.txt")

    let anyCase = try await Self.search(TextSearchQuery(text: "rate"), in: fixture)
    let matchingCase = try await Self.search(
      TextSearchQuery(text: "Rate", matchesCase: true),
      in: fixture,
    )
    let wholeWord = try await Self.search(
      TextSearchQuery(text: "rate", matchesCase: true, matchesWholeWord: true),
      in: fixture,
    )
    let literal = try await Self.search(TextSearchQuery(text: "rate(x)"), in: fixture)
    let expression = try await Self.search(
      TextSearchQuery(text: "rate(L|\\()", isRegularExpression: true),
      in: fixture,
    )

    #expect(anyCase.first?.hits.map(\.line) == [1, 2, 3, 4])
    #expect(matchingCase.first?.hits.map(\.line) == [1])
    #expect(wholeWord.first?.hits.map(\.line) == [2, 4])
    #expect(literal.first?.hits.map(\.line) == [4])
    #expect(expression.first?.hits.map(\.line) == [3, 4])
  }

  @Test func lettersPastASCIIFoldTheirCaseAndMatchWhole() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    try fixture.write("café au lait\nCAFÉ\n", to: "a.txt")

    let folded = try await Self.search(TextSearchQuery(text: "é"), in: fixture)
    let expression = try await Self.search(
      TextSearchQuery(text: "caf.", matchesCase: true, isRegularExpression: true),
      in: fixture,
    )

    #expect(folded.first?.hits.map(\.line) == [1, 2])
    #expect(expression.first?.hits.first?.text == "café au lait")
    #expect(expression.first?.hits.first?.matches == [0..<4])
  }

  @Test func aWholeWordInsideALongerWordOfNonASCIILettersIsNotListed() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    try fixture.write("café au lait\ncaf alone\n", to: "a.txt")

    let wholeWord = try await Self.search(
      TextSearchQuery(text: "caf", matchesWholeWord: true),
      in: fixture,
    )

    #expect(wholeWord.first?.hits.map(\.line) == [2])
  }

  @Test func textHoldingANewlineMatchesNoLineThoughGitWouldSplitIt() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    try fixture.write("foo\nbar\n", to: "a.txt")

    let literal = try await Self.search(TextSearchQuery(text: "foo\nbar"), in: fixture)
    let expression = try await Self.search(
      TextSearchQuery(text: "foo\nbar", isRegularExpression: true),
      in: fixture,
    )

    #expect(literal.isEmpty)
    #expect(expression.isEmpty)
  }

  @Test func aRepositoryRecursingIntoSubmodulesIsStillSearched() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    _ = try await fixture.runner.run(
      ["config", "submodule.recurse", "true"],
      in: fixture.project.folder,
    )
    try fixture.write("marker\n", to: "a.txt")

    let files = try await Self.search(TextSearchQuery(text: "marker"), in: fixture)

    #expect(files.map(\.path) == ["a.txt"])
  }

  @Test func aPathStartingWithABangIsLeftOut() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    try fixture.write("x\n", to: "src/a.js")
    try fixture.write("x\n", to: "src/a.test.js")
    try fixture.write("x\n", to: "docs/a.md")

    let files = try await Self.search(
      TextSearchQuery(text: "x", paths: "src/ !*.test.js"),
      in: fixture,
    )

    #expect(files.map(\.path) == ["src/a.js"])
  }

  @Test func nothingMatchingEndsWithNoFilesNotAFailure() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }

    #expect(try await Self.search(TextSearchQuery(text: "absent-text-here"), in: fixture).isEmpty)
  }

  @Test func anExpressionGitCannotReadFailsWithGitsMessage() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    try fixture.write("x\n", to: "a.txt")

    let failure = await #expect(throws: TextSearchFailure.self) {
      try await Self.search(
        TextSearchQuery(text: "rate(", isRegularExpression: true),
        in: fixture,
      )
    }

    #expect(failure?.message.isEmpty == false)
  }

  @Test func gitSearchesInAUTF8LocaleWhateverTheAppInherited() async throws {
    let fake = try FakeGit.make(
      #"case "$*" in *grep*) printf '%s' "$LC_ALL" > "$SCRATCH/locale" ;; esac"#
    )
    defer { fake.tearDown() }

    for try await _ in fake.coordinator.git.searchText(
      TextSearchQuery(text: "x"),
      in: fake.directory,
      stoppingAfter: .max,
    ) {}

    let locale = try String(contentsOf: fake.directory.appending(path: "locale"), encoding: .utf8)
    #expect(locale == "en_US.UTF-8")
  }

  @Test func endingTheIterationStopsGit() async throws {
    let fake = try FakeGit.make(
      """
      case "$*" in
        *grep*)
          echo $$ > "$SCRATCH/pid"
          printf 'a.txt\\0%d\\0x\\nb.txt\\0%d\\0y\\n' 1 2
          sleep 60 ;;
      esac
      """
    )
    defer { fake.tearDown() }

    for try await batch in fake.coordinator.git.searchText(
      TextSearchQuery(text: "x"),
      in: fake.directory,
      stoppingAfter: .max,
    ) {
      #expect(batch.map(\.path) == ["a.txt"])
      break
    }
    let pidText = try String(contentsOf: fake.directory.appending(path: "pid"), encoding: .utf8)
    let pid = try #require(pid_t(pidText.trimmingCharacters(in: .whitespacesAndNewlines)))

    try await waitUntil { kill(pid, 0) != 0 }
    #expect(kill(pid, 0) != 0)
  }

  @Test func gitStoppedAtTheLimitHasHandedAMatchPastItSoTheCapShows() async throws {
    let fake = try FakeGit.make(
      """
      case "$*" in
        *grep*)
          i=1
          while [ $i -le 1000 ]; do printf 'a.txt\\0%d\\0x\\n' $i; i=$((i+1)); done
          sleep 0.5
          printf 'b.txt\\0%d\\0x\\nc.txt\\0%d\\0x\\n' 1 1
          sleep 60 ;;
      esac
      """
    )
    defer { fake.tearDown() }
    let limit = TextSearchOutputParser.hitsPerPiece

    var handed = 0
    for try await batch in fake.coordinator.git.searchText(
      TextSearchQuery(text: "x"),
      in: fake.directory,
      stoppingAfter: limit,
    ) {
      handed += batch.reduce(0) { $0 + $1.matchCount }
    }

    #expect(handed > limit)
  }

  @Test func gitStopsOncePastTheLimitWhetherOrNotAnyoneReads() async throws {
    let fake = try FakeGit.make(
      """
      case "$*" in
        *grep*)
          echo $$ > "$SCRATCH/pid"
          printf 'a.txt\\0%d\\0x\\nb.txt\\0%d\\0x\\nc.txt\\0%d\\0x\\n' 1 2 3
          sleep 60 ;;
      esac
      """
    )
    defer { fake.tearDown() }
    let pidFile = fake.directory.appending(path: "pid")

    let unread = fake.coordinator.git.searchText(
      TextSearchQuery(text: "x"),
      in: fake.directory,
      stoppingAfter: 1,
    )

    try await waitUntil { FileManager.default.fileExists(atPath: pidFile.path) }
    let pidText = try String(contentsOf: pidFile, encoding: .utf8)
    let pid = try #require(pid_t(pidText.trimmingCharacters(in: .whitespacesAndNewlines)))
    try await waitUntil { kill(pid, 0) != 0 }
    #expect(kill(pid, 0) != 0)
    withExtendedLifetime(unread) {}
  }

  @Test func endingTheIterationStopsTheListingOfFilesForcedIn() async throws {
    let fake = try FakeGit.make(
      """
      case "$*" in
        *ls-files*)
          echo $$ > "$SCRATCH/listing"
          sleep 60 ;;
        *grep*)
          printf 'a.txt\\0%d\\0x\\nb.txt\\0%d\\0y\\n' 1 2
          sleep 60 ;;
      esac
      """
    )
    defer { fake.tearDown() }
    let listing = fake.directory.appending(path: "listing")

    for try await _ in fake.coordinator.git.searchText(
      TextSearchQuery(text: "x"),
      in: fake.directory,
      stoppingAfter: .max,
    ) {
      try await waitUntil { FileManager.default.fileExists(atPath: listing.path) }
      break
    }
    let pidText = try String(contentsOf: listing, encoding: .utf8)
    let pid = try #require(pid_t(pidText.trimmingCharacters(in: .whitespacesAndNewlines)))

    try await waitUntil { kill(pid, 0) != 0 }
    #expect(kill(pid, 0) != 0)
  }

  @Test func gitKilledWithNothingSaidFailsWithItsStatus() async throws {
    let fake = try FakeGit.make("kill -9 $$")
    defer { fake.tearDown() }

    let failure = await #expect(throws: TextSearchFailure.self) {
      for try await _ in fake.coordinator.git.searchText(
        TextSearchQuery(text: "x"),
        in: fake.directory,
        stoppingAfter: .max,
      ) {}
    }

    #expect(failure?.message.isEmpty == true)
    #expect(failure?.status != 0)
  }
}
