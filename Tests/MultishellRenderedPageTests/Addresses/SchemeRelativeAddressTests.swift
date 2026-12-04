import Testing

@testable import MultishellRenderedPage

struct SchemeRelativeAddressTests {
  @Test func onlyAnAddressNamingAHostButNoSchemeIsReadOverHTTPS() {
    #expect(
      SchemeRelativeAddress.overHTTPS("//cdn.example.com/a.png") == "https://cdn.example.com/a.png"
    )
    #expect(SchemeRelativeAddress.overHTTPS("///etc/a.png") == nil)
    #expect(SchemeRelativeAddress.overHTTPS("https://example.com/a.png") == nil)
    #expect(SchemeRelativeAddress.overHTTPS("docs//a.png") == nil)
  }

  @Test func rawHTMLKeepsEveryAddressButASchemeRelativeSourceOrLink() {
    let html = #"<img alt="//x" src="docs//a.png"><a href="///etc">e</a><a data-href="//x">d</a>"#

    #expect(SchemeRelativeAddress.overHTTPS(inHTML: html) == html)
  }

  @Test func textBetweenTagsIsLeftAsWritten() {
    let html =
      #"<pre>Load it with &lt;script src="//cdn.example.com/a.js"&gt; or set href=//x.example</pre>"#

    #expect(SchemeRelativeAddress.overHTTPS(inHTML: html) == html)
  }

  @Test func everyCandidateInASrcsetIsReadOverHTTPS() {
    let html = #"<source srcset="//cdn.example/dark.png 1x, //cdn.example/dark@2x.png 2x">"#

    #expect(
      SchemeRelativeAddress.overHTTPS(inHTML: html)
        == #"<source srcset="https://cdn.example/dark.png 1x, https://cdn.example/dark@2x.png 2x">"#
    )
  }
}
