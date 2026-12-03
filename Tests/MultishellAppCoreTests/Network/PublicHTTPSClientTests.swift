import Foundation
import Network
import Synchronization
import TestScratch
import Testing

@testable import MultishellAppCore

@Suite(.serialized)
struct PublicHTTPSClientTests {
  private static let byteLimit = 64 << 10

  private let overLoopback = PublicHTTPSClient(isAllowed: { _ in true }, usesTLS: false)

  private func address(_ path: String, on server: LoopbackHTTPServer) async throws -> URL {
    let port = try #require(try await server.start().port)
    return try #require(URL(string: "https://127.0.0.1:\(port)\(path)"))
  }

  private func get(_ url: URL, with client: PublicHTTPSClient? = nil) async throws -> HTTPReply {
    try await (client ?? overLoopback).get(url, accepting: "image/*", byteLimit: Self.byteLimit)
  }

  @Test func aRequestCarriesTheHostItWasWrittenWithAndNothingAboutTheAsker() async throws {
    let server = try LoopbackHTTPServer()
    defer { server.stop() }
    let url = try await address("/badge.svg?size=2", on: server)

    let reply = try await get(url)

    #expect(reply.mimeType == "image/svg+xml")
    #expect(reply.body.count > 0)
    let request = try #require(server.requests.first)
    #expect(request.hasPrefix("GET /badge.svg?size=2 HTTP/1.1\r\n"))
    #expect(request.contains("\r\nHost: 127.0.0.1:\(url.port ?? 0)\r\n"))
    #expect(request.contains("\r\nAccept: image/*\r\n"))
    #expect(!request.localizedCaseInsensitiveContains("referer"))
    #expect(!request.localizedCaseInsensitiveContains("cookie"))
  }

  @Test func aRedirectOverHTTPSIsFollowed() async throws {
    let server = try LoopbackHTTPServer()
    defer { server.stop() }

    let reply = try await get(address("/moved/badge.svg", on: server))

    #expect(reply.mimeType == "image/svg+xml")
    #expect(server.requests.count == 2)
  }

  @Test func aRedirectToPlainHTTPIsRefusedUnasked() async throws {
    let server = try LoopbackHTTPServer()
    defer { server.stop() }
    let url = try await address("/plain/badge.svg", on: server)

    await #expect(throws: PublicHTTPSClient.Refused.self) { try await get(url) }
    #expect(server.requests.count == 1)
  }

  @Test func aReplyPastTheByteLimitIsRefused() async throws {
    let server = try LoopbackHTTPServer()
    defer { server.stop() }
    let within = Self.byteLimit - 1024
    let past = Self.byteLimit + 1

    let port = try #require(try await server.start().port)
    let whole = try #require(URL(string: "https://127.0.0.1:\(port)/large/\(within)"))
    let cut = try #require(URL(string: "https://127.0.0.1:\(port)/large/\(past)"))

    #expect(try await get(whole).body.count == within)
    await #expect(throws: PublicHTTPSClient.Refused.self) { try await get(cut) }
  }

  @Test func aReplyCutOffByTheTimeLimitIsRefused() async throws {
    let server = try LoopbackHTTPServer()
    defer { server.stop() }
    let client = PublicHTTPSClient(
      isAllowed: { _ in true },
      usesTLS: false,
      timeLimit: .milliseconds(200),
    )
    let url = try await address("/stalled", on: server)

    await #expect(throws: PublicHTTPSClient.Refused.self) { try await get(url, with: client) }
  }

  @Test func aReplyCutOffByAResetIsRefused() async throws {
    let server = try LoopbackHTTPServer()
    defer { server.stop() }
    let url = try await address("/reset", on: server)

    await #expect(throws: PublicHTTPSClient.Refused.self) { try await get(url) }
  }

  @Test func aRequestWaitsForAConnectionSlotBeforeConnecting() async throws {
    let server = try LoopbackHTTPServer()
    defer { server.stop() }
    let slots = AsyncSemaphore(slots: 1)
    let client = PublicHTTPSClient(isAllowed: { _ in true }, usesTLS: false, connections: slots)
    let url = try await address("/badge.svg", on: server)
    try await slots.take()

    let fetch = Task { try await get(url, with: client) }
    try await waitUntil { slots.waitingCount == 1 }
    let requestsWhileWaiting = server.requests.count
    slots.give()

    #expect(requestsWhileWaiting == 0)
    #expect(try await fetch.value.status == 200)
    let again = Task { try? await get(url, with: client) }
    #expect(await again.value(within: .seconds(5))??.status == 200)
  }

  @Test func aRequestCancelledBeforeItConnectsEndsAtOnceAndGivesItsSlotBack() async throws {
    let server = try LoopbackHTTPServer()
    defer { server.stop() }
    let slots = AsyncSemaphore(slots: 1)
    let client = PublicHTTPSClient(isAllowed: { _ in true }, usesTLS: false, connections: slots)
    let stalled = try await address("/stalled", on: server)
    let badge = try #require(URL(string: "/badge.svg", relativeTo: stalled)?.absoluteURL)

    let cancelled = Task {
      withUnsafeCurrentTask { $0?.cancel() }
      return try? await get(stalled, with: client)
    }
    let again = Task { try? await get(badge, with: client) }

    #expect(await cancelled.value(within: .seconds(5)) != nil)
    #expect(await again.value(within: .seconds(5))??.status == 200)
  }

  @Test func aPortPastTheLastIsRefusedRatherThanClampedToIt() throws {
    let past = try #require(URL(string: "https://example.com:70000/a.png"))
    let last = try #require(URL(string: "https://example.com:65535/a.png"))
    let unnamed = try #require(URL(string: "https://example.com/a.png"))

    #expect(PublicHTTPSClient.port(of: past) == nil)
    #expect(PublicHTTPSClient.port(of: last)?.rawValue == 65535)
    #expect(PublicHTTPSClient.port(of: unnamed)?.rawValue == 443)
  }

  @Test(arguments: ["printer.local", "Printer.LOCAL."])
  func aHostOnTheLocalNetworksMulticastNamesIsNeverLookedUp(host: String) async throws {
    let looked = Mutex<[String]>([])
    let resolver = HostResolver { name in
      looked.withLock { $0.append(name) }
      return []
    }
    let client = PublicHTTPSClient(isAllowed: { _ in true }, usesTLS: false, resolver: resolver)
    let url = try #require(URL(string: "https://\(host)/logo.png"))

    await #expect(throws: PublicHTTPSClient.Refused.self) { try await get(url, with: client) }
    #expect(looked.withLock { $0.isEmpty })
  }

  @Test(arguments: ["127.0.0.1", "user@127.0.0.1"])
  func aHostOnThisMacIsNeverConnectedTo(host: String) async throws {
    let server = try LoopbackHTTPServer()
    defer { server.stop() }
    let port = try #require(try await server.start().port)
    let url = try #require(URL(string: "https://\(host):\(port)/badge.svg"))

    await #expect(throws: PublicHTTPSClient.Refused.self) {
      try await get(url, with: PublicHTTPSClient())
    }
    #expect(server.requests.isEmpty)
  }
}
