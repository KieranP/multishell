import Foundation
import Network
import Synchronization

/// One request on one connection to an address already checked, read until the server
/// closes it cleanly, under a size cap and a time limit.
final class PinnedHTTPConnection: Sendable {
  /// The app gave the reply up: past its size cap, out of time, or cancelled.
  struct Abandoned: Error {}

  private static let readSize = 64 << 10

  private let connection: NWConnection
  private let byteLimit: Int
  private let timeLimit: Duration
  private let queue = DispatchQueue(label: "PinnedHTTPConnection")
  /// The app's own cancel completes the open receive as whole, though the reply is cut.
  private let isEndedByApp = Mutex(false)

  /// `serverName` names the host for TLS, which checks the certificate against it.
  init(
    to address: ResolvedAddress,
    port: NWEndpoint.Port,
    serverName: String?,
    byteLimit: Int,
    timeLimit: Duration,
  ) {
    self.byteLimit = byteLimit
    self.timeLimit = timeLimit
    let parameters: NWParameters
    if let serverName {
      let tls = NWProtocolTLS.Options()
      sec_protocol_options_set_tls_server_name(tls.securityProtocolOptions, serverName)
      parameters = NWParameters(tls: tls)
    } else {
      parameters = .tcp
    }
    connection = NWConnection(host: NWEndpoint.Host(address.text), port: port, using: parameters)
  }

  func exchange(_ request: Data) async throws -> Data {
    let timer = Task { [self] in
      try await Task.sleep(for: timeLimit)
      end()
    }
    defer { timer.cancel() }
    return try await withTaskCancellationHandler {
      connection.stateUpdateHandler = { [weak self] state in
        switch state {
        case .ready: self?.connection.send(content: request, completion: .idempotent)
        case .waiting, .failed: self?.end()
        default: break
        }
      }
      connection.start(queue: queue)
      defer { connection.cancel() }
      var reply = Data()
      while true {
        let (data, isComplete) = try await receive()
        if let data { reply.append(data) }
        guard reply.count <= byteLimit else { throw Abandoned() }
        if isComplete {
          guard !isEndedByApp.withLock({ $0 }) else { throw Abandoned() }
          return reply
        }
      }
    } onCancel: {
      end()
    }
  }

  private func end() {
    isEndedByApp.withLock { $0 = true }
    connection.cancel()
  }

  /// A reset completes the receive as whole too, but with the error it ended on.
  private func receive() async throws -> (Data?, isComplete: Bool) {
    try await withCheckedThrowingContinuation { continuation in
      connection.receive(minimumIncompleteLength: 1, maximumLength: Self.readSize) {
        data,
        _,
        isComplete,
        error in
        if let error {
          continuation.resume(throwing: error)
        } else {
          continuation.resume(returning: (data, isComplete))
        }
      }
    }
  }
}
