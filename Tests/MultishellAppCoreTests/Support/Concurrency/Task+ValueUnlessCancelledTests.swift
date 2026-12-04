import TestScratch
import Testing

@testable import MultishellAppCore

@Suite
struct TaskValueUnlessCancelledTests {
  @Test func aTaskThatEndsGivesItsValue() async {
    let task = Task<Int, Never> { 42 }
    #expect(await task.valueUnlessCancelled() == 42)
  }

  @Test func cancellingTheWaiterGivesNilAndLeavesTheTaskRunning() async throws {
    let released = AtomicFlag()
    let task = Task<Bool, Never> {
      while !released.isRaised, !Task.isCancelled {
        try? await Task<Never, Never>.sleep(for: .milliseconds(10))
      }
      return Task.isCancelled
    }
    let waiter = Task { await task.valueUnlessCancelled() }

    waiter.cancel()

    #expect(await waiter.value == nil)
    released.raise()
    #expect(await task.value == false)
  }

  @Test func aWaiterCancelledBeforeItWaitsGivesNil() async {
    let released = AtomicFlag()
    let task = Task<Int, Never> {
      while !released.isRaised { try? await Task<Never, Never>.sleep(for: .milliseconds(10)) }
      return 1
    }
    let waiter = Task {
      withUnsafeCurrentTask { $0?.cancel() }
      return await task.valueUnlessCancelled()
    }

    #expect(await waiter.value == nil)
    released.raise()
  }
}
