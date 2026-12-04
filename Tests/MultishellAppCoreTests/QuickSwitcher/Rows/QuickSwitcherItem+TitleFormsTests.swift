import Testing

@testable import MultishellAppCore

@Suite
struct QuickSwitcherItemTitleFormsTests {
  private static func item(project: String, branch: String, tail: String) -> QuickSwitcherItem {
    QuickSwitcherItem(
      target: .project("demo"),
      kind: .worktree,
      title: QuickSwitcherItem.path([project, branch, tail]),
      location: "",
      branchSpan: QuickSwitcherItem.branchSpan(of: branch, after: project),
    )
  }

  @Test func aBranchGivesUpItsPrefixThenItsEllipsisAsTheSidebarsDoes() {
    let item = Self.item(project: "demo", branch: "feature/sidebar-polish", tail: "Claude Code")

    #expect(
      item.titleForms.map(\.text) == [
        "demo › feature/sidebar-polish › Claude Code",
        "demo › …/sidebar-polish › Claude Code",
        "demo › sidebar-polish › Claude Code",
      ]
    )
  }

  @Test func eachTypedLetterAFormStillDrawsStaysOnTheSameCharacter() {
    var item = Self.item(project: "demo", branch: "feature/sidebar-polish", tail: "Claude Code")
    item.titleOffsets = [0, 7, 15, 32]

    let bold = item.titleForms.map { form in
      let characters = Array(form.text)
      return form.matchedOffsets.sorted().map { String(characters[$0]) }
    }

    #expect(bold == [["d", "f", "s", "C"], ["d", "s", "C"], ["d", "s", "C"]])
  }

  @Test func aTypedPrefixSlashStaysBoldWhereTheEllipsisFormStillDrawsIt() {
    var item = Self.item(project: "demo", branch: "feature/sidebar-polish", tail: "Claude Code")
    item.titleOffsets = [14, 15]

    let bold = item.titleForms.map { form in
      let characters = Array(form.text)
      return form.matchedOffsets.sorted().map { String(characters[$0]) }
    }

    #expect(bold == [["/", "s"], ["/", "s"], ["s"]])
  }

  @Test func aBranchWithNoSlashOrARowWithNoBranchHasOneForm() {
    let plain = Self.item(project: "demo", branch: "main", tail: "Shell")
    let command = QuickSwitcherItem(
      target: .command(path: ["View"]),
      kind: .command,
      title: "View",
      location: "",
    )

    #expect(plain.titleForms.map(\.text) == ["demo › main › Shell"])
    #expect(command.titleForms.map(\.text) == ["View"])
  }
}
