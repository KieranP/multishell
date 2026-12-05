import Testing

@testable import MultishellRenderedPage

struct RemoteImageAddressTests {
  @Test func onlyAnHTTPSAddressIsAskedOfTheApp() {
    #expect(
      RemoteImageAddress.throughApp("HTTPS://img.example.com/a.png")
        == "multishell-remote://img.example.com/a.png"
    )
    #expect(RemoteImageAddress.throughApp("http://img.example.com/a.png") == nil)
    #expect(RemoteImageAddress.throughApp("docs/a.png") == nil)
  }

  @Test func rawHTMLKeepsALinkAndEveryAttributeButAnImagesSourcesAsWritten() {
    let html =
      #"<a href="https://x.example/">x</a><img alt="https://x.example/a.png" data-src="https://x">"#

    #expect(RemoteImageAddress.throughApp(inHTML: html) == html)
  }

  @Test func anAddressInsideAnImagesQueryIsLeftAsWritten() {
    let html = #"<img src="https://x.example/a?u=https://y.example/b">"#

    #expect(
      RemoteImageAddress.throughApp(inHTML: html)
        == #"<img src="multishell-remote://x.example/a?u=https://y.example/b">"#
    )
  }

  @Test(arguments: [
    (
      #"<img alt='x src="' src="https://h/a.png">"#,
      #"<img alt='x src="' src="multishell-remote://h/a.png">"#,
    ),
    (#"<img alt=it's src=https://h/a.png>"#, #"<img alt=it's src=multishell-remote://h/a.png>"#),
  ])
  func aSourceAfterAValueHoldingAQuoteIsStillAskedOfTheApp(html: String, routed: String) {
    #expect(RemoteImageAddress.throughApp(inHTML: html) == routed)
  }

  @Test func textBetweenTagsIsLeftAsWritten() {
    let html = #"<pre>&lt;img src="https://x.example/a.png"&gt; src=https://y.example/b.png</pre>"#

    #expect(RemoteImageAddress.throughApp(inHTML: html) == html)
  }

  @Test func aCommaInASrcStartsNoSecondAddress() {
    let html = #"<img src="https://x.example/a?u=1,https://y.example/b">"#

    #expect(
      RemoteImageAddress.throughApp(inHTML: html)
        == #"<img src="multishell-remote://x.example/a?u=1,https://y.example/b">"#
    )
  }

  @Test func aSourceAfterASlashOrAClosingQuoteRatherThanASpaceIsStillAskedOfTheApp() {
    let html = #"<img/src="https://x.example/a.png"><img alt="x"src='https://y.example/b.png'>"#

    #expect(
      RemoteImageAddress.throughApp(inHTML: html)
        == #"<img/src="multishell-remote://x.example/a.png">"#
        + #"<img alt="x"src='multishell-remote://y.example/b.png'>"#
    )
  }
}
