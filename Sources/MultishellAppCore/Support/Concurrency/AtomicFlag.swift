import Synchronization

/// A Bool raised once and read from any thread, such as by work queued on Dispatch
/// that a cancelled task can no longer stop.
public final class AtomicFlag: Sendable {
  private let value = Atomic(false)

  public var isRaised: Bool { value.load(ordering: .acquiring) }

  public init() {}

  public func raise() { value.store(true, ordering: .releasing) }
}
