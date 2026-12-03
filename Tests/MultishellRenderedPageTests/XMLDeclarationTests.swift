import Testing

@testable import MultishellRenderedPage

struct XMLDeclarationTests {
  @Test func aDeclaredEncodingBecomesUTF8InEitherQuotesAndNothingElseChanges() {
    #expect(
      XMLDeclaration.declaringUTF8(#"<?xml version="1.0" encoding="ISO-8859-1"?><svg/>"#)
        == #"<?xml version="1.0" encoding="UTF-8"?><svg/>"#
    )
    #expect(
      XMLDeclaration.declaringUTF8("\u{FEFF}<?xml version='1.0' encoding='Shift_JIS'?><svg/>")
        == "\u{FEFF}<?xml version='1.0' encoding='UTF-8'?><svg/>"
    )
    #expect(
      XMLDeclaration.declaringUTF8(#"<?xml version="1.0"?><svg/>"#)
        == #"<?xml version="1.0"?><svg/>"#
    )
    #expect(
      XMLDeclaration.declaringUTF8(#"<svg><text>encoding="latin1"</text></svg>"#)
        == #"<svg><text>encoding="latin1"</text></svg>"#
    )
  }
}
