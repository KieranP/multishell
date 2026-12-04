import Foundation
import MultishellCore
import Network

/// GETs over HTTPS from the first public address a host resolves to, every redirect
/// resolved and checked again; see Docs/design/files/rendered-tabs.md.
public struct PublicHTTPSClient: Sendable {
  /// No address allowed, a redirect off HTTPS or past the limit, or no whole reply.
  struct Refused: Error {}

  private static let redirectLimit = 5
  private static let defaultPort = 443
  /// As many as a browser opens to one host: each connection holds its reply whole.
  private static let sharedConnections = AsyncSemaphore(slots: 6)

  /// Which address may be connected to; tests widen it to the loopback.
  private let isAllowed: @Sendable (ResolvedAddress) -> Bool
  /// Off only in tests, whose server speaks plain HTTP.
  private let usesTLS: Bool
  /// For one connection, from its start to the reply's end.
  private let timeLimit: Duration
  private let resolver: HostResolver
  private let connections: AsyncSemaphore

  public init() {
    self.init(isAllowed: \.isPublic, usesTLS: true)
  }

  init(
    isAllowed: @escaping @Sendable (ResolvedAddress) -> Bool,
    usesTLS: Bool,
    timeLimit: Duration = .seconds(20),
    connections: AsyncSemaphore? = nil,
    resolver: HostResolver = HostResolver(),
  ) {
    self.resolver = resolver
    self.isAllowed = isAllowed
    self.usesTLS = usesTLS
    self.timeLimit = timeLimit
    self.connections = connections ?? Self.sharedConnections
  }

  /// No cookie, referrer or language: the server learns the address asked and nothing more.
  private static func request(for url: URL, host: String, accepting mediaRange: String) -> Data {
    let path = url.path(percentEncoded: true)
    let query = url.query(percentEncoded: true).map { "?" + $0 } ?? ""
    let hostName = host.contains(":") ? "[\(host)]" : host
    let hostHeader = url.port.map { "\(hostName):\($0)" } ?? hostName
    let lines = [
      "GET \(path.isEmpty ? "/" : path)\(query) HTTP/1.1",
      "Host: \(hostHeader)",
      "Accept: \(mediaRange)",
      "Accept-Encoding: identity",
      "Connection: close",
      "User-Agent: Multishell",
    ]
    return Data((lines.joined(separator: "\r\n") + "\r\n\r\n").utf8)
  }

  /// Only ever on the local network, and asking for one can raise macOS's Local Network prompt.
  private static func isMulticastDNSName(_ host: String) -> Bool {
    let name = host.lowercased()
    return name.hasSuffix(".local") || name.hasSuffix(".local.")
  }

  static func port(of url: URL) -> NWEndpoint.Port? {
    UInt16(exactly: url.port ?? defaultPort).flatMap(NWEndpoint.Port.init(rawValue:))
  }

  /// The reply that ends the redirects, whatever its status.
  public func get(
    _ url: URL,
    accepting mediaRange: String,
    byteLimit: Int,
  ) async throws -> HTTPReply {
    var asked = url
    for _ in 0...Self.redirectLimit {
      let reply = try await exchange(asked, accepting: mediaRange, byteLimit: byteLimit)
      guard let next = reply.redirect(from: asked) else { return reply }
      guard next.scheme?.lowercased() == "https" else { throw Refused() }
      asked = next
    }
    throw Refused()
  }

  private func exchange(
    _ url: URL,
    accepting mediaRange: String,
    byteLimit: Int,
  ) async throws -> HTTPReply {
    guard let host = url.host(percentEncoded: false), !host.isEmpty,
      !Self.isMulticastDNSName(host), let port = Self.port(of: url)
    else { throw Refused() }
    let addresses = await resolver.addresses(of: host)
    guard let address = addresses.first(where: isAllowed) else { throw Refused() }
    guard (try? await connections.take()) != nil else { throw Refused() }
    defer { connections.give() }
    let connection = PinnedHTTPConnection(
      to: address,
      port: port,
      serverName: usesTLS ? host : nil,
      byteLimit: byteLimit,
      timeLimit: timeLimit,
    )
    let request = Self.request(for: url, host: host, accepting: mediaRange)
    guard let bytes = try? await connection.exchange(request), let reply = HTTPReply(bytes)
    else { throw Refused() }
    return reply
  }
}
