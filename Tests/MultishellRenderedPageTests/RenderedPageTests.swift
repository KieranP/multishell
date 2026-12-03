import Foundation
import Testing

@testable import MultishellRenderedPage

struct RenderedPageTests {
  @Test func thePolicyComesBeforeTheBodyAndAllowsOnlyImagesTheAppOrThePageHolds() throws {
    let page = RenderedPage.markdown(
      "<meta http-equiv=\"Content-Security-Policy\" content=\"img-src *\">",
      style: "body{}",
    )

    let policy = try #require(
      page.range(of: "default-src 'none'; img-src multishell-file: multishell-remote: data:;")
    )
    let body = try #require(page.range(of: "<article>"))
    #expect(policy.upperBound < body.lowerBound)
    #expect(page.contains("<style>body{}</style>"))
    #expect(page.contains("<body class=\"markdown\">"))
  }

  @Test func anSVGIsDrawnAsAnImageFromItsOwnText() throws {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>"

    let page = RenderedPage.svg(svg, style: "")

    let encoded = Data(svg.utf8).base64EncodedString()
    #expect(page.contains("<img class=\"svg\" src=\"data:image/svg+xml;base64,\(encoded)\""))
    #expect(!page.contains("<script>"))
    #expect(page.contains("<body class=\"svg\">"))
  }
}
