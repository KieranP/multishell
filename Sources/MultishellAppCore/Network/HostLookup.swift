import Synchronization

/// A lookup queued for the resolver, which its fetch may abandon before it starts.
final class HostLookup: Sendable {
  private let abandoned = Mutex(false)

  var isAbandoned: Bool {
    abandoned.withLock { $0 }
  }

  func abandon() {
    abandoned.withLock { $0 = true }
  }
}
