import Foundation
import TestScratch
import Testing

@testable import MultishellCore

/// A stored trust answer holds this form, so a change to it re-asks every question.
@Suite
struct HexDigestTests {
  @Test func theDigestIsLowercaseHexSHA256OfTheBytes() {
    #expect(
      HexDigest.sha256(of: Data())
        == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    )
    #expect(
      HexDigest.sha256(of: Data("abc".utf8))
        == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    )
    #expect(
      HexDigest.sha256(of: Data([0x00, 0x01, 0xff, 0xfe]))
        == "5e90fe977790507860b03456633c9ad88ea951cd8a6620d3e37ca43c160c15ae",
      "bytes, not text",
    )
  }
}
