import Foundation
import Testing

@testable import MultishellAppCore

struct RenderedRemoteImageTests {
  private func reply(_ head: String, _ body: String = "<svg/>") throws -> HTTPReply {
    let text = head.replacingOccurrences(of: "\n", with: "\r\n") + "\r\n\r\n" + body
    return try #require(HTTPReply(Data(text.utf8)))
  }

  @Test func anImageAnsweredInFullIsDrawnWithItsType() throws {
    let image = RenderedRemoteImage(try reply("HTTP/1.1 200 OK\nContent-Type: image/svg+xml"))

    #expect(image == RenderedRemoteImage(body: Data("<svg/>".utf8), mimeType: "image/svg+xml"))
  }

  @Test(arguments: [
    "HTTP/1.1 200 OK\nContent-Type: text/html",
    "HTTP/1.1 200 OK",
    "HTTP/1.1 404 Not Found\nContent-Type: image/png",
    "HTTP/1.1 206 Partial Content\nContent-Type: image/png",
  ])
  func aReplyThatIsNoWholeImageIsNotDrawn(head: String) throws {
    #expect(RenderedRemoteImage(try reply(head)) == nil)
  }
}
