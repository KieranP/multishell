import Testing

@testable import MultishellAppCore
@testable import MultishellCore

struct RenderedPageSourceTests {
  private func source(_ lines: [DiffLine], marksStaging: Bool = false) -> RenderedPageSource {
    RenderedPageSource(
      kind: .markdown,
      rows: FileTabRows(lines: lines, marksStaging: marksStaging),
      theme: .multishellDark,
      font: FileFont(family: nil, size: 13),
    )
  }

  @Test func rowsMarkedAfreshOverTheSameTextOnDiskAreTheSamePage() {
    let unchanged = [DiffLine(kind: .context, oldNumber: 1, newNumber: 1, text: "# Title")]
    let withALineRemoved = [
      DiffLine(kind: .context, oldNumber: 1, newNumber: 1, text: "# Title"),
      DiffLine(kind: .removed, oldNumber: 2, newNumber: nil, text: "old"),
    ]

    #expect(source(unchanged) == source(unchanged, marksStaging: true))
    #expect(source(unchanged) == source(withALineRemoved))
    #expect(
      source(unchanged)
        != source([DiffLine(kind: .context, oldNumber: 1, newNumber: 1, text: "# Other")])
    )
  }
}
