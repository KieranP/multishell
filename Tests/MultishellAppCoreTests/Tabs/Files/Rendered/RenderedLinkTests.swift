import Foundation
import Testing

@testable import MultishellAppCore

struct RenderedLinkTests {
  @Test func aWebLinkIsAPageAWorktreeLinkAFileAndAnyOtherRefused() throws {
    let web = try #require(URL(string: "https://example.com/docs"))
    let file = RenderedFileURL.url(ofFileAt: "docs/api.md")

    #expect(RenderedLink(web) == .webPage(web))
    #expect(RenderedLink(file) == .file(path: "docs/api.md"))
    #expect(RenderedLink(try #require(URL(string: "mailto:a@example.com"))) == .refused)
    #expect(RenderedLink(try #require(URL(string: "javascript:alert(1)"))) == .refused)
  }

  @Test func onlyAFragmentOnThePagesOwnAddressStaysWithinThePage() throws {
    let page = RenderedFileURL.url(ofFileAt: "README.md")

    let heading = try #require(URL(string: "#rate-limits", relativeTo: page)).absoluteURL
    let other = try #require(URL(string: "api.md#rate-limits", relativeTo: page)).absoluteURL
    let queried = try #require(URL(string: "README.md?plain=1#usage", relativeTo: page))
      .absoluteURL

    #expect(RenderedLink.isWithinPage(heading, page: page))
    #expect(!RenderedLink.isWithinPage(other, page: page))
    #expect(!RenderedLink.isWithinPage(page, page: page), "the page itself is a reload")
    #expect(!RenderedLink.isWithinPage(queried, page: page), "a query loads afresh")
  }

  @Test func aFragmentStaysWithinThePageWhateverCaseItsAddressEscapesAreIn() throws {
    let page = RenderedFileURL.url(ofFileAt: "café notes.md")
    let lowercased = try #require(
      URL(string: "multishell-file://worktree/caf%c3%a9%20notes.md#usage")
    )

    #expect(RenderedLink.isWithinPage(lowercased, page: page))
  }
}
