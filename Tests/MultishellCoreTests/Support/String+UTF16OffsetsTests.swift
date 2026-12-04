import MultishellCore
import Testing

@Suite
struct StringUTF16OffsetsTests {
  @Test func anOffsetInsideASurrogatePairMovesPastIt() {
    #expect("a😀b".scalarBoundary(atOrAfterUTF16Offset: 2) == 3)
    #expect("a😀b".scalarBoundary(atOrAfterUTF16Offset: 1) == 1)
    #expect("ab".scalarBoundary(atOrAfterUTF16Offset: 9) == 2)
  }

  @Test func aSliceIsTheTextOverItsUnitsAndEmptyWhereItSplitsACharacter() {
    #expect("a😀b".utf16Slice(1..<3) == "😀")
    #expect("a😀b".utf16Slice(1..<2).isEmpty)
  }
}
