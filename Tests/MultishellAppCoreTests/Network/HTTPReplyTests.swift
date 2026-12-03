import Foundation
import Testing

@testable import MultishellAppCore

struct HTTPReplyTests {
  private func reply(_ head: String, _ body: String = "") -> Data {
    Data((head.replacingOccurrences(of: "\n", with: "\r\n") + "\r\n\r\n" + body).utf8)
  }

  @Test func aReplyGivesItsStatusTypeAndTheBodyItsLengthCounts() throws {
    let response = try #require(
      HTTPReply(
        reply(
          "HTTP/1.1 200 OK\nContent-Type: image/svg+xml; charset=utf-8\nContent-Length: 4",
          "<svg>",
        )
      )
    )

    #expect(response.status == 200)
    #expect(response.mimeType == "image/svg+xml")
    #expect(response.body == Data("<svg".utf8))
    #expect(response.redirect(from: try #require(URL(string: "https://example.com/a"))) == nil)
  }

  @Test func aChunkedBodyIsJoined() throws {
    let response = try #require(
      HTTPReply(
        reply(
          "HTTP/1.1 200 OK\nTransfer-Encoding: chunked",
          "3\r\nabc\r\na;x=1\r\n0123456789\r\n0\r\n\r\n",
        )
      )
    )

    #expect(response.body == Data("abc0123456789".utf8))
  }

  @Test func aRedirectNamesWhereItLeadsResolvedFromTheAddressAsked() throws {
    let asked = try #require(URL(string: "https://img.example.com/badge/a.svg"))
    let moved = try #require(
      HTTPReply(reply("HTTP/1.1 302 Found\nLocation: /badge/b.svg\nContent-Length: 0"))
    )

    #expect(moved.redirect(from: asked)?.absoluteString == "https://img.example.com/badge/b.svg")
  }

  @Test func aReplyWithoutAHeadOrWithABrokenChunkIsNone() {
    #expect(HTTPReply(Data("HTTP/1.1 200 OK\r\n".utf8)) == nil)
    #expect(HTTPReply(Data("garbage\r\n\r\n".utf8)) == nil)
    #expect(
      HTTPReply(reply("HTTP/1.1 200 OK\nTransfer-Encoding: chunked", "zz\r\nabc")) == nil
    )
  }

  @Test func aBodyCutShortOfItsLengthIsNone() {
    #expect(HTTPReply(reply("HTTP/1.1 200 OK\nContent-Length: 10", "<svg>")) == nil)
  }

  @Test(arguments: [
    ("Content-Length: -1", "abc"),
    ("Transfer-Encoding: chunked", "-2\r\nab\r\n0\r\n\r\n"),
    ("Transfer-Encoding: chunked", "7fffffffffffffff\r\nab\r\n0\r\n\r\n"),
  ])
  func aNegativeOrOverflowingLengthIsNone(header: String, body: String) {
    #expect(HTTPReply(reply("HTTP/1.1 200 OK\n\(header)", body)) == nil)
  }

  @Test func anInterimHeadBeforeTheReplyIsPassedOver() throws {
    let parsed = try #require(
      HTTPReply(
        reply(
          "HTTP/1.1 103 Early Hints\nLink: </a.css>\n\nHTTP/1.1 200 OK\nContent-Type: image/png",
          "png",
        )
      )
    )

    #expect(parsed.status == 200)
    #expect(parsed.mimeType == "image/png")
    #expect(parsed.body == Data("png".utf8))
  }
}
