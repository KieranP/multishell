import Testing

@testable import MultishellAppCore

struct AddressBlockTests {
  @Test func aPrefixShorterThanItsLengthIsReadAsEndingInZeros() {
    let teredo = AddressBlock(words: [0x2001], 32)

    #expect(teredo.contains([0x20, 0x01, 0, 0] + Array(repeating: 1, count: 12)))
    #expect(!teredo.contains([0x20, 0x01, 0, 1] + Array(repeating: 0, count: 12)))
  }

  @Test func aLengthInsideAByteComparesOnlyItsLeadingBits() {
    let shared = AddressBlock([100, 64], 10)

    #expect(shared.contains([100, 127, 255, 255]))
    #expect(!shared.contains([100, 128, 0, 0]))
    #expect(!shared.contains([100, 63, 255, 255]))
  }

  @Test func anAddressShorterThanTheBlockIsOutsideIt() {
    #expect(!AddressBlock(words: [0x2001], 32).contains([0x20, 0x01]))
  }
}
