import Foundation
import Network
import Synchronization

/// Serves a 2 by 2 SVG on the loopback, keeping each request. `/moved/x` and `/plain/x` go
/// to `/x` over https and http, `/large/n` sends n bytes, `/stalled` stops, `/reset` resets.
public final class LoopbackHTTPServer: Sendable {
  private static let image = Data(
    #"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"/>"#.utf8
  )

  private static let stalledReply = Data(
    "HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\n\r\n<svg".utf8
  )

  private let listener: NWListener
  private let queue = DispatchQueue(label: "LoopbackHTTPServer")
  private let requestLog = Recorder<String>()
  private let stallsClosed = Mutex(0)
  private let startWaiter = Mutex<CheckedContinuation<UInt16?, any Error>?>(nil)

  public var requests: [String] { requestLog.received }

  /// Stalled replies whose client has closed the connection.
  public var stallsClosedByClient: Int {
    stallsClosed.withLock { $0 }
  }

  public init() throws {
    let parameters = NWParameters.tcp
    parameters.requiredLocalEndpoint = .hostPort(host: .ipv4(.loopback), port: .any)
    listener = try NWListener(using: parameters)
  }

  private static func address(port: UInt16?) throws -> URL {
    guard let port, let url = URL(string: "http://127.0.0.1:\(port)/") else {
      throw URLError(.cannotConnectToHost)
    }
    return url
  }

  /// The address to fetch from, once the server listens; a second call gives it again.
  public func start() async throws -> URL {
    guard listener.state != .ready else { return try Self.address(port: listener.port?.rawValue) }
    listener.newConnectionHandler = { [weak self] connection in self?.answer(connection) }
    let port: UInt16? = try await withCheckedThrowingContinuation { continuation in
      startWaiter.withLock { $0 = continuation }
      listener.stateUpdateHandler = { [weak self, listener] state in
        switch state {
        case .ready: self?.settleStart(.success(listener.port?.rawValue))
        case .failed(let error), .waiting(let error): self?.settleStart(.failure(error))
        case .cancelled: self?.settleStart(.failure(CancellationError()))
        default: return
        }
        listener.stateUpdateHandler = nil
      }
      listener.start(queue: queue)
    }
    return try Self.address(port: port)
  }

  /// Later calls find nothing to resume; a `stop()` right after the start can still reach
  /// the handler before it clears itself.
  private func settleStart(_ result: Result<UInt16?, any Error>) {
    startWaiter.withLock { $0.take() }?.resume(with: result)
  }

  public func stop() {
    listener.cancel()
  }

  private func answer(_ connection: NWConnection) {
    connection.start(queue: queue)
    connection.receive(minimumIncompleteLength: 1, maximumLength: 65_536) {
      [weak self] data, _, _, _ in
      let request = data.map { String(decoding: $0, as: UTF8.self) } ?? ""
      self?.requestLog.record(request)
      if request.hasPrefix("GET /stalled") {
        connection.send(content: Self.stalledReply, completion: .idempotent)
        connection.receive(minimumIncompleteLength: 1, maximumLength: 1) {
          [weak self] _, _, _, _ in
          self?.stallsClosed.withLock { $0 += 1 }
        }
        return
      }
      if request.hasPrefix("GET /reset ") {
        connection.send(
          content: Self.stalledReply,
          completion: .contentProcessed { _ in connection.forceCancel() },
        )
        return
      }
      connection.send(
        content: self?.reply(to: request) ?? Data(),
        completion: .contentProcessed { _ in connection.cancel() },
      )
    }
  }

  private func reply(to request: String) -> Data {
    let path = request.split(separator: " ").dropFirst().first ?? "/"
    let port = listener.port?.rawValue ?? 0
    if path.hasPrefix("/moved/") {
      return redirectReply(to: String(path.dropFirst("/moved".count)))
    }
    if path.hasPrefix("/large/"), let size = Int(path.dropFirst("/large/".count)) {
      return imageReply(Data(count: size))
    }
    if path.hasPrefix("/plain/") {
      return redirectReply(to: "http://127.0.0.1:\(port)" + path.dropFirst("/plain".count))
    }
    return imageReply(Self.image)
  }

  private func imageReply(_ body: Data) -> Data {
    let head =
      "HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\n"
      + "Content-Length: \(body.count)\r\nConnection: close\r\n\r\n"
    return Data(head.utf8) + body
  }

  private func redirectReply(to location: String) -> Data {
    Data("HTTP/1.1 302 Found\r\nLocation: \(location)\r\nConnection: close\r\n\r\n".utf8)
  }
}
