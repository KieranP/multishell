import Synchronization

/// Lets at most `slots` callers hold a slot at once, the rest waiting in order. A waiter
/// cancelled leaves the queue, so work given up holds up nothing behind it.
public final class AsyncSemaphore: Sendable {
  private struct Waiter {
    let id: UInt64
    let continuation: CheckedContinuation<Void, any Error>
  }

  private struct State {
    var free: Int
    var waiting: [Waiter] = []
    var lastID: UInt64 = 0
  }

  private let state: Mutex<State>

  var waitingCount: Int {
    state.withLock { $0.waiting.count }
  }

  public init(slots: Int) {
    state = Mutex(State(free: slots))
  }

  /// Throws `CancellationError`, holding no slot, once the caller is cancelled.
  public func take() async throws {
    let id = state.withLock { state in
      state.lastID += 1
      return state.lastID
    }
    try await withTaskCancellationHandler {
      try await withCheckedThrowingContinuation { continuation in
        let isGranted: Bool? = state.withLock { state in
          guard !Task.isCancelled else { return nil }
          guard state.free == 0 else {
            state.free -= 1
            return true
          }
          state.waiting.append(Waiter(id: id, continuation: continuation))
          return false
        }
        switch isGranted {
        case true?: continuation.resume()
        case nil: continuation.resume(throwing: CancellationError())
        case false?: return
        }
      }
    } onCancel: {
      let cancelled = state.withLock { state in
        state.waiting.firstIndex { $0.id == id }.map { state.waiting.remove(at: $0) }
      }
      cancelled?.continuation.resume(throwing: CancellationError())
    }
  }

  public func give() {
    let next = state.withLock { state in
      guard !state.waiting.isEmpty else {
        state.free += 1
        return nil as Waiter?
      }
      return state.waiting.removeFirst()
    }
    next?.continuation.resume()
  }
}
