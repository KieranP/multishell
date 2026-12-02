import Foundation
import Testing

@testable import MultishellAppCore

struct RenderedNavigationTests {
  private let page = RenderedFileURL.url(ofFileAt: "README.md")

  private func navigation(
    to address: String,
    isClick: Bool = false,
    opensNewWindow: Bool = false,
    awaitsOwnLoad: Bool = false,
  ) throws -> RenderedNavigation {
    RenderedNavigation(
      url: try #require(URL(string: address, relativeTo: page)).absoluteURL,
      isClick: isClick,
      opensNewWindow: opensNewWindow,
      page: page,
      awaitsOwnLoad: awaitsOwnLoad,
    )
  }

  @Test func aClickOnAHeadingScrollsAndOneElsewhereOpensByTheClickedLinkRule() throws {
    let api = try #require(URL(string: "api.md", relativeTo: page)).absoluteURL

    #expect(try navigation(to: "#usage", isClick: true) == .scrollWithinPage)
    #expect(try navigation(to: "api.md", isClick: true) == .openLink(api))
    #expect(try navigation(to: "#usage", opensNewWindow: true) != .scrollWithinPage)
  }

  @Test func onlyTheAppsOwnLoadIsLetThroughWithoutAClick() throws {
    #expect(try navigation(to: "README.md", awaitsOwnLoad: true) == .loadOwnPage)
    #expect(try navigation(to: "file:///etc/hosts") == .cancel)
    #expect(
      RenderedNavigation(
        url: nil,
        isClick: true,
        opensNewWindow: false,
        page: page,
        awaitsOwnLoad: true,
      ) == .cancel
    )
  }
}
