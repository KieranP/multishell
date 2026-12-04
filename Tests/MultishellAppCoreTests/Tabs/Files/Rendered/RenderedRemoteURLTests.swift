import Foundation
import Testing

@testable import MultishellAppCore

struct RenderedRemoteURLTests {
  @Test func anHTTPSAddressGoesThroughTheAppAndComesBackWhole() throws {
    let web = try #require(URL(string: "https://img.example.com:8443/badge.svg?style=flat"))

    let throughApp = try #require(RenderedRemoteURL.url(of: web))

    #expect(
      throughApp.absoluteString == "multishell-remote://img.example.com:8443/badge.svg?style=flat"
    )
    #expect(RenderedRemoteURL.webAddress(of: throughApp) == web)
  }

  @Test func onlyHTTPSGoesThroughTheApp() throws {
    #expect(RenderedRemoteURL.url(of: try #require(URL(string: "http://example.com/a.png"))) == nil)
    #expect(
      RenderedRemoteURL.webAddress(of: RenderedFileURL.url(ofFileAt: "docs/a.png")) == nil
    )
  }
}
