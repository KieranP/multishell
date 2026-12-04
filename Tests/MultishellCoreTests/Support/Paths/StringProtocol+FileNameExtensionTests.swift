import Testing

@testable import MultishellCore

struct StringProtocolFileNameExtensionTests {
  @Test func theExtensionIsWhatFollowsTheLastDot() {
    #expect("archive.tar.gz".fileNameExtension == "gz")
    #expect("README.md"[...].fileNameExtension == "md")
  }

  @Test func aNameWithNoDotOrADotfileHasNone() {
    #expect("Makefile".fileNameExtension == nil)
    #expect(".gitignore".fileNameExtension == nil)
  }
}
