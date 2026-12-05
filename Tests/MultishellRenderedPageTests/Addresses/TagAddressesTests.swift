import Testing

@testable import MultishellRenderedPage

struct TagAddressesTests {
  private static func upcased(_ tag: String) -> String {
    TagAddresses.rewriting(in: tag, of: ["src", "href"]) { address in address.uppercased() }
  }

  @Test func aPrependCharacterBeforeTheClosingQuoteIsKept() {
    #expect(Self.upcased("<img src=\"a\u{0600}\">") == "<img src=\"A\u{0600}\">")
  }

  @Test func aValueOpeningAQuoteItNeverClosesIsRewrittenWhole() {
    #expect(Self.upcased(#"<img src="p😀>"#) == #"<img src="P😀>"#)
  }

  @Test func aLoneQuoteIsLeftAsWritten() {
    #expect(Self.upcased(#"<a href=">"#) == #"<a href=">"#)
  }
}
