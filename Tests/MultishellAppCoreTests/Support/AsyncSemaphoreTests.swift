import Foundation
import TestScratch
import Testing

@testable import MultishellAppCore

struct AsyncSemaphoreTests {
  @Test func aTakerPastTheSlotsWaitsUntilOneIsGivenBack() async throws {
    let semaphore = AsyncSemaphore(slots: 1)
    try await semaphore.take()
    let second = Task { try await semaphore.take() }
    try await waitUntil { semaphore.waitingCount == 1 }

    semaphore.give()

    try await second.value
    #expect(semaphore.waitingCount == 0)
  }

  @Test func aWaiterCancelledLeavesTheQueueAndTakesNoSlot() async throws {
    let semaphore = AsyncSemaphore(slots: 1)
    try await semaphore.take()
    let waiter = Task { try await semaphore.take() }
    try await waitUntil { semaphore.waitingCount == 1 }

    waiter.cancel()

    await #expect(throws: CancellationError.self) { try await waiter.value }
    #expect(semaphore.waitingCount == 0)
    semaphore.give()
    try await semaphore.take()
  }

  @Test func aTakerAlreadyCancelledIsRefusedEvenWithASlotFree() async {
    let semaphore = AsyncSemaphore(slots: 1)
    let taker = Task {
      withUnsafeCurrentTask { $0?.cancel() }
      try await semaphore.take()
    }

    await #expect(throws: CancellationError.self) { try await taker.value }
  }
}
