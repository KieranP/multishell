import Testing

@testable import MultishellAppCore
@testable import MultishellCore

@Suite
struct ChangeLetterFillTests {
  @Test func aSelectedRowsSquareIsThePanelsGroundAndAnotherRowsIsItsFill() {
    #expect(ChangeLetterFill.colorKey(onSelectedRow: true) == .background)
    #expect(ChangeLetterFill.colorKey(onSelectedRow: false) == .fill)
  }
}
