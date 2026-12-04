import MultishellCore
import Testing

@testable import MultishellAppCore

@Suite
struct FilesPanelWidthTests {
  @Test func thePanelTakesAtMostHalfTheDetailArea() {
    #expect(FilesPanelWidth.range(inDetailOfWidth: 2000) == 250...1000)
    #expect(FilesPanelWidth.range(inDetailOfWidth: 600) == 250...300)
    #expect(FilesPanelWidth.range(inDetailOfWidth: 100) == 250...250)
  }

  @Test func aDragToTheLeftWidensThePanel() {
    let range = 220.0...900.0
    #expect(FilesPanelWidth.dragged(from: 280, by: -40, in: range) == 320)
    #expect(FilesPanelWidth.dragged(from: 280, by: 900, in: range) == 220)
  }
}
