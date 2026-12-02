import Foundation
import Testing

@testable import MultishellAppCore

struct RenderedFileURLTests {
  @Test func aFilesAddressRoundTripsSpacesAndAccentsIncluded() throws {
    let url = RenderedFileURL.url(ofFileAt: "docs/Read me é.md")

    #expect(url.scheme == "multishell-file")
    #expect(RenderedFileURL.path(of: url) == "docs/Read me é.md")
  }

  @Test func aRelativeLinkResolvesFromTheFilesFolderAndCannotClimbAboveTheWorktree() throws {
    let page = RenderedFileURL.url(ofFileAt: "docs/guide/README.md")

    let sibling = try #require(URL(string: "../api.md#limits", relativeTo: page))
    let climbing = try #require(URL(string: "../../../../etc/passwd", relativeTo: page))
    let rooted = try #require(URL(string: "/images/logo.png", relativeTo: page))

    #expect(RenderedFileURL.path(of: sibling.absoluteURL) == "docs/api.md")
    #expect(RenderedFileURL.path(of: climbing.absoluteURL) == "etc/passwd")
    #expect(RenderedFileURL.path(of: rooted.absoluteURL) == "images/logo.png")
  }

  @Test func anotherSchemeOrHostOrTheRootIsNoPath() throws {
    #expect(RenderedFileURL.path(of: try #require(URL(string: "https://worktree/a.md"))) == nil)
    #expect(
      RenderedFileURL.path(of: try #require(URL(string: "multishell-file://other/a.md"))) == nil
    )
    #expect(
      RenderedFileURL.path(of: try #require(URL(string: "multishell-file://worktree/"))) == nil
    )
  }
}
