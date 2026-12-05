import Foundation
import MultishellCore
import Testing

@testable import MultishellAppCore
@testable import MultishellGitKit

@Suite
struct FileTreeTests {
  private static let tracked = TrackedFiles.sample(
    paths: [
      "README.md", "Sources/App/main.swift", "Sources/App/View.swift",
      "Tests/AppTests/Detail/A.swift",
      "vendor",
    ],
    submodulePaths: ["vendor"],
  )

  private static let changes = [
    StatusChange(
      path: "Tests/AppTests/Detail/A.swift",
      kind: .modified,
      lines: .counted(insertions: 4, deletions: 1),
    ),
    StatusChange(
      path: "new.txt",
      kind: .added,
      lines: .counted(insertions: 2, deletions: 0),
    ),
  ]

  private static var unopenableRow: FileTreeRow {
    let tracked = TrackedFiles.sample(paths: ["gone.txt"], notCheckedOutPaths: ["gone.txt"])
    return FileTree(FileTreeSources(tracked: tracked, status: nil)).rows(state: FilesPanelState())[
      0
    ]
  }

  private static func status(_ changes: [StatusChange], untracked: [String] = []) -> WorktreeStatus
  {
    var status = WorktreeStatus()
    status.untracked = untracked.count
    status.untrackedPaths = untracked
    status.changedFiles = changes.count
    status.setChanges(changes)
    return status
  }

  @Test func theChangedCountTakesEachPathOnceAndNoneOfAnOpenedSubmodules() {
    let removedButKept = StatusChange(
      path: "new.txt",
      kind: .deleted,
      lines: .counted(insertions: 0, deletions: 2),
    )
    let submoduleChange = StatusChange(
      path: "lib.c",
      kind: .modified,
      lines: .counted(insertions: 1, deletions: 0),
    )
    var sources = FileTreeSources(
      tracked: Self.tracked,
      status: Self.status(Self.changes + [removedButKept]),
    )
    sources.submodules["vendor"] = SubmoduleReading(
      tracked: .empty,
      status: Self.status([submoduleChange]),
    )

    #expect(FileTree(sources).changedFileCount == 2)
  }

  @Test func allListsFoldersFirstAndShutWithADotWhereTheyHoldAChange() {
    let tree = FileTree(
      FileTreeSources(
        tracked: Self.tracked,
        status: Self.status(Self.changes, untracked: ["new.txt"]),
      )
    )

    let rows = tree.rows(state: FilesPanelState())

    #expect(rows.map(\.name) == ["Sources", "Tests", "vendor", "new.txt", "README.md"])
    #expect(rows.map(\.holdsChange) == [false, true, false, false, false])
    #expect(rows.first { $0.name == "vendor" }?.isRepository == true)
    #expect(
      rows.first { $0.name == "new.txt" }?.lineCounts
        == FileLineCounts(insertions: 2, deletions: 0)
    )
  }

  @Test func anOpenedFolderShowsItsContentsOneLevelIn() {
    let tree = FileTree(FileTreeSources(tracked: Self.tracked, status: nil))
    var state = FilesPanelState()
    state.expandedFolders = ["Sources", "Sources/App"]

    let rows = tree.rows(state: state)

    #expect(rows.map(\.name).prefix(4) == ["Sources", "App", "main.swift", "View.swift"])
    #expect(rows.map(\.depth).prefix(4) == [0, 1, 2, 2])
  }

  @Test func theChangesListShowsOnlyChangesWithEachChainOfSingleChildFoldersMerged() {
    let tree = FileTree(
      FileTreeSources(
        tracked: Self.tracked,
        status: Self.status(Self.changes, untracked: ["new.txt"]),
      )
    )
    var state = FilesPanelState()
    state.mode = .changes

    #expect(tree.rows(state: state).map(\.name) == ["Tests/AppTests/Detail", "A.swift", "new.txt"])
    state.collapsedChangesFolders = ["Tests/AppTests/Detail"]
    #expect(tree.rows(state: state).map(\.name) == ["Tests/AppTests/Detail", "new.txt"])
    #expect(tree.changedFileCount == 2)
  }

  @Test func branchChangesAreMarkedInPlaceOfTheStatusReadsAndListTheirOwnPaths() {
    let committed = StatusChange(
      path: "Sources/App/View.swift",
      kind: .modified,
      lines: .counted(insertions: 7, deletions: 0),
    )
    let deleted = StatusChange(
      path: "Sources/Old.swift",
      kind: .deleted,
      lines: .counted(insertions: 0, deletions: 3),
    )
    let tree = FileTree(
      FileTreeSources(
        tracked: Self.tracked,
        status: Self.status(Self.changes, untracked: ["new.txt"]),
        branchChanges: [committed, deleted],
      )
    )
    var state = FilesPanelState()
    state.mode = .changes

    let files = tree.rows(state: state).filter { !$0.isFolder }
    #expect(files.map(\.name) == ["View.swift", "Old.swift"])
    #expect(files.first?.lineCounts == FileLineCounts(insertions: 7, deletions: 0))
    #expect(tree.changedFileCount == 2)
  }

  @Test func aFilterListsEveryMatchingFileFlatWithItsFolder() {
    let tree = FileTree(FileTreeSources(tracked: Self.tracked, status: nil))
    var state = FilesPanelState()
    state.filterText = "VIEW"

    let rows = tree.rows(state: state)

    #expect(rows.map(\.name) == ["View.swift"])
    #expect(rows.first?.parentFolder == "Sources/App")
  }

  @Test func aFilteredFileWhoseNameStartsWithACombiningMarkKeepsTheMark() {
    let tracked = TrackedFiles.sample(paths: ["docs/\u{0301}e.txt"])
    let tree = FileTree(FileTreeSources(tracked: tracked, status: nil))
    var state = FilesPanelState()
    state.filterText = "txt"

    let rows = tree.rows(state: state)

    #expect(rows.map(\.name) == ["\u{0301}e.txt"])
    #expect(rows.first?.parentFolder == "docs")
  }

  @Test func aFilterListsASubmoduleOrNestedRepositoryAsARepositoryByName() {
    let submoduleMoved = StatusChange(
      path: "vendor",
      kind: .modified,
      lines: .counted(insertions: 0, deletions: 0),
    )
    let nestedAdded = StatusChange(path: "nested/", kind: .added, lines: .notCounted)
    let tree = FileTree(
      FileTreeSources(
        tracked: Self.tracked,
        status: Self.status([submoduleMoved, nestedAdded], untracked: ["nested/"]),
      )
    )
    var files = FilesPanelState()
    files.filterText = "e"
    var changes = files
    changes.mode = .changes

    let repositories = [files, changes].map { state in
      tree.rows(state: state).filter(\.isRepository).map { [$0.path, $0.name, "\($0.isFolder)"] }
    }

    #expect(repositories[0] == [["nested", "nested", "true"], ["vendor", "vendor", "true"]])
    #expect(repositories[1] == repositories[0])
    #expect(tree.rows(state: changes).allSatisfy { $0.isRepository })
  }

  @Test func aFileReplacedByAFolderOfItsNameKeepsARowBesideTheFolder() {
    let deleted = StatusChange(
      path: "docs",
      kind: .deleted,
      lines: .counted(insertions: 0, deletions: 2),
    )
    let added = StatusChange(path: "docs/x.md", kind: .added, lines: .notCounted)
    let tree = FileTree(
      FileTreeSources(
        tracked: .sample(paths: ["docs"]),
        status: Self.status([deleted, added], untracked: ["docs/x.md"]),
      )
    )
    var files = FilesPanelState()
    files.expandedFolders = ["docs"]
    var changes = files
    changes.mode = .changes

    for state in [files, changes] {
      let rows = tree.rows(state: state).filter { $0.path == "docs" }
      #expect(rows.map(\.isFolder).sorted { !$0 && $1 } == [false, true], "\(state.mode)")
      #expect(Set(rows.map(\.id)).count == 2)
      #expect(rows.first { !$0.isFolder }?.changeKind == .deleted)
      #expect(rows.first(where: \.isFolder)?.changeKind == nil)
    }
  }

  @Test func aSubmoduleInsideAnOpenedSubmoduleIsAFolderThatOpens() {
    var sources = FileTreeSources(tracked: .sample(paths: ["sub"], submodulePaths: ["sub"]))
    sources.submodules["sub"] = SubmoduleReading(
      tracked: .sample(paths: ["inner", "a.txt"], submodulePaths: ["inner"]),
      status: nil,
    )
    var state = FilesPanelState()
    state.expandedFolders = ["sub"]

    let inner = FileTree(sources).rows(state: state).first { $0.path == "sub/inner" }

    #expect(inner?.isFolder == true)
    #expect(inner?.isRepository == true)
  }

  @Test func aNestedRepositoryGitListsWithItsSlashKeepsItsChangeKind() {
    let nestedAdded = StatusChange(path: "nested/", kind: .added, lines: .notCounted)
    let tree = FileTree(
      FileTreeSources(
        tracked: .empty,
        status: Self.status([nestedAdded], untracked: ["nested/"]),
      )
    )
    var changes = FilesPanelState()
    changes.mode = .changes
    var filtered = changes
    filtered.filterText = "nest"

    let kinds = [changes, filtered].map { state in
      tree.rows(state: state).first { $0.path == "nested" }?.changeKind
    }

    #expect(kinds == [.added, .added])
  }

  @Test func aNestedRepositoryOnceOpenedStillMatchesAChangesFilterWhenShut() {
    let nestedAdded = StatusChange(path: "nested/", kind: .added, lines: .notCounted)
    var sources = FileTreeSources(
      tracked: .empty,
      status: Self.status([nestedAdded], untracked: ["nested/"]),
    )
    sources.submodules["nested"] = SubmoduleReading(tracked: .empty, status: nil)
    var state = FilesPanelState()
    state.mode = .changes
    state.filterText = "nest"

    #expect(FileTree(sources).rows(state: state).map(\.path) == ["nested"])
  }

  @Test func aDeletedFileTheIndexNoLongerHasIsStillListed() {
    let gone = StatusChange(
      path: "old.txt",
      kind: .deleted,
      lines: .counted(insertions: 0, deletions: 3),
    )

    let rows = FileTree(FileTreeSources(tracked: Self.tracked, status: Self.status([gone]))).rows(
      state: FilesPanelState()
    )

    #expect(rows.first { $0.name == "old.txt" }?.changeKind == .deleted)
  }

  @Test func aPathThatIsNotUTF8ListsButDoesNotOpen() {
    let tracked = TrackedFiles.sample(paths: ["caf\u{FFFD}.txt", "plain.txt"])

    let rows = FileTree(FileTreeSources(tracked: tracked, status: nil)).rows(
      state: FilesPanelState()
    )

    #expect(rows.map(\.isOpenable) == [false, true])
  }

  @Test func aNestedRepositoryListedWithItsSlashIsAFolder() {
    let tree = FileTree(
      FileTreeSources(tracked: .empty, status: Self.status([], untracked: ["nested/"]))
    )

    #expect(
      tree.rows(state: FilesPanelState()).map { [$0.name, "\($0.isRepository)"] } == [
        ["nested", "true"]
      ]
    )
  }

  @Test func whatGitIgnoresListsGreyedAndAnOpenedIgnoredFolderListsWhatIsOnDisk() {
    var sources = FileTreeSources(tracked: Self.tracked)
    sources.ignoredEntries = ["node_modules/", "debug.log"]
    sources.ignoredFolderEntries = [
      "node_modules": [IgnoredFolderEntry(name: "left-pad", isFolder: true)]
    ]
    var state = FilesPanelState()
    state.expandedFolders = ["node_modules"]

    let rows = FileTree(sources).rows(state: state)

    let ignored = rows.filter(\.isIgnored).map(\.path)
    #expect(ignored == ["node_modules", "node_modules/left-pad", "debug.log"])
    #expect(rows.first { $0.path == "node_modules/left-pad" }?.isFolder == true)
    #expect(rows.first { $0.path == "README.md" }?.isIgnored == false)
  }

  @Test func aFileUntrackedIntoAnOpenedIgnoredFolderListsOnceUnderAFilter() {
    let untracking = StatusChange(path: "dist/keep.txt", kind: .deleted, lines: .notCounted)
    var sources = FileTreeSources(tracked: Self.tracked, status: Self.status([untracking]))
    sources.ignoredEntries = ["dist/"]
    sources.ignoredFolderEntries = [
      "dist": [IgnoredFolderEntry(name: "keep.txt", isFolder: false)]
    ]
    var state = FilesPanelState()
    state.expandedFolders = ["dist"]
    state.filterText = "keep"

    let rows = FileTree(sources).rows(state: state)

    #expect(rows.map(\.path) == ["dist/keep.txt"])
  }

  @Test func aFilterLeavesOutAShutFoldersFileWhoseNameStartsWithACombiningMark() {
    var sources = FileTreeSources(tracked: Self.tracked)
    sources.ignoredEntries = ["node_modules/"]
    sources.ignoredFolderEntries = [
      "node_modules": [IgnoredFolderEntry(name: "\u{0301}pad.js", isFolder: false)]
    ]
    var state = FilesPanelState()
    state.filterText = "pad"

    let rows = FileTree(sources).rows(state: state)

    #expect(rows.isEmpty, "\(rows.map(\.path))")
  }

  @Test func anIgnoredOrUnopenableNameIsFaintAnUnchangedFileQuietAndAChangeStrong() {
    var sources = FileTreeSources(tracked: Self.tracked, status: Self.status(Self.changes))
    sources.ignoredEntries = ["debug.log"]
    let rows = FileTree(sources).rows(state: FilesPanelState())
    let byName = Dictionary(rows.map { ($0.name, $0.emphasis) }, uniquingKeysWith: { a, _ in a })

    #expect(byName["debug.log"] == .faint)
    #expect(byName["README.md"] == .quiet)
    #expect(byName["new.txt"] == .strong)
    #expect(byName["Sources"] == .strong)
    #expect(Self.unopenableRow.emphasis == .faint)
  }

  @Test func onlyAShutFolderHoldingAChangeShowsTheChangeDot() {
    let tree = FileTree(FileTreeSources(tracked: Self.tracked, status: Self.status(Self.changes)))
    var expanded = FilesPanelState()
    expanded.expandedFolders = ["Tests"]

    let shut = tree.rows(state: FilesPanelState())
    let open = tree.rows(state: expanded)

    #expect(shut.filter(\.showsChangeDot).map(\.path) == ["Tests"])
    #expect(open.filter(\.showsChangeDot).map(\.path).contains("Tests") == false)
    #expect(shut.first { $0.path == "new.txt" }?.showsChangeDot == false)
  }

  @Test func aTreeOnTheLastChangesForTheSameChangedPathsShowsTheNewCounts() {
    let before = FileTree(
      FileTreeSources(tracked: Self.tracked, status: Self.status(Self.changes))
    )
    let moved = Self.changes.map { change in
      StatusChange(
        path: change.path,
        kind: change.kind,
        lines: .counted(insertions: 9, deletions: 9),
      )
    }
    let sources = FileTreeSources(tracked: Self.tracked, status: Self.status(moved))

    let after = FileTree(sources, listing: before.listing, changes: before.changes)

    var state = FilesPanelState()
    state.mode = .changes
    let rows = after.rows(state: state).filter { !$0.isFolder }
    #expect(rows.map(\.path) == ["new.txt", "Tests/AppTests/Detail/A.swift"].sorted())
    #expect(rows.allSatisfy { $0.lineCounts == FileLineCounts(insertions: 9, deletions: 9) })
  }

  @Test func aPathListedRemovedAndNewTakesTheNewFilesKindWhicheverComesFirst() {
    let removed = StatusChange(
      path: "a.txt",
      kind: .deleted,
      lines: .counted(insertions: 0, deletions: 1),
    )
    let new = StatusChange(
      path: "a.txt",
      kind: .added,
      lines: .counted(insertions: 1, deletions: 0),
    )
    var state = FilesPanelState()
    state.mode = .changes

    let kinds = [[removed, new], [new, removed]].map { changes in
      FileTree(FileTreeSources(tracked: Self.tracked, branchChanges: changes))
        .rows(state: state).first { $0.path == "a.txt" }?.changeKind
    }

    #expect(kinds == [.added, .added])
  }
}
