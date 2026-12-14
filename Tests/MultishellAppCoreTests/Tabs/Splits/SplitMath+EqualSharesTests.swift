import Testing

@testable import MultishellAppCore

@Suite
struct SplitMathEqualSharesTests {
  @Test func unevenPanesAreGivenAnEqualShareEach() {
    #expect(SplitMath.equalShares(replacing: [3, 1]) == [1, 1])
    #expect(SplitMath.equalShares(replacing: [1.5, 0.5, 1]) == [1, 1, 1])
  }

  @Test func panesAlreadyEvenAskForNoWrite() {
    #expect(SplitMath.equalShares(replacing: [1, 1]) == nil)
    #expect(SplitMath.equalShares(replacing: [2, 2, 2]) == nil, "even, though not ones")
  }
}
