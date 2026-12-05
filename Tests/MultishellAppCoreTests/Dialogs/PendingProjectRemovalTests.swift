import Foundation
import Testing

@testable import MultishellAppCore
@testable import MultishellCore

@Suite
struct PendingProjectRemovalTests {
  @Test func theMessageCountsLiveTerminalsAndSaysTheDiskIsUntouched() {
    let none = PendingProjectRemoval.message(liveTerminals: 0)
    #expect(none.hasPrefix("Takes the project and its worktrees out of the sidebar."))
    #expect(!none.contains("terminal"))
    #expect(none.contains("Nothing on disk is touched"))
    #expect(PendingProjectRemoval.message(liveTerminals: 1).contains("1 open terminal will"))
    #expect(PendingProjectRemoval.message(liveTerminals: 3).contains("3 open terminals will"))
  }

  @Test func theRequestCarriesItsProjectAndItsWindow() {
    let project = Project(folder: URL(fileURLWithPath: "/repos/demo"))
    let pending = PendingProjectRemoval(project: project, window: .settings)
    #expect(pending.id == project.id)
    #expect(pending.title == "Remove project demo?")
    #expect(pending.window == .settings)
  }
}
