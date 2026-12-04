import Darwin
import Foundation

/// Looks a host up off the shared dispatch pool: a stalled resolver would otherwise hold a
/// thread per fetch, and every file read waits on that pool.
struct HostResolver: Sendable {
  static let lookupsAtOnce = 4

  private static let lookups = {
    let queue = OperationQueue()
    queue.name = "HostResolver"
    queue.maxConcurrentOperationCount = lookupsAtOnce
    queue.qualityOfService = .utility
    return queue
  }()

  private let lookUp: @Sendable (String) -> [ResolvedAddress]

  init() {
    lookUp = Self.systemAddresses
  }

  /// `lookUp` blocks; tests stand in for the system's resolver with it.
  init(lookUp: @escaping @Sendable (String) -> [ResolvedAddress]) {
    self.lookUp = lookUp
  }

  private static func systemAddresses(of host: String) -> [ResolvedAddress] {
    var hints = addrinfo()
    hints.ai_family = AF_UNSPEC
    hints.ai_socktype = SOCK_STREAM
    var list: UnsafeMutablePointer<addrinfo>?
    guard getaddrinfo(host, nil, &hints, &list) == 0, let first = list else { return [] }
    defer { freeaddrinfo(first) }
    return sequence(first: first, next: { $0.pointee.ai_next }).compactMap { info in
      guard let socketAddress = info.pointee.ai_addr else { return nil }
      switch Int32(socketAddress.pointee.sa_family) {
      case AF_INET:
        return socketAddress.withMemoryRebound(to: sockaddr_in.self, capacity: 1) { ipv4 in
          var address = ipv4.pointee.sin_addr
          return .ipv4(withUnsafeBytes(of: &address) { Array($0) })
        }

      case AF_INET6:
        return socketAddress.withMemoryRebound(to: sockaddr_in6.self, capacity: 1) { ipv6 in
          var address = ipv6.pointee.sin6_addr
          return .ipv6(withUnsafeBytes(of: &address) { Array($0) })
        }

      default:
        return nil
      }
    }
  }

  /// In the resolver's own order; none for a fetch stopped while its lookup waited.
  func addresses(of host: String) async -> [ResolvedAddress] {
    let abandoned = AtomicFlag()
    return await withTaskCancellationHandler {
      await withCheckedContinuation { continuation in
        Self.lookups.addOperation { [lookUp] in
          continuation.resume(returning: abandoned.isRaised ? [] : lookUp(host))
        }
      }
    } onCancel: {
      abandoned.raise()
    }
  }
}
