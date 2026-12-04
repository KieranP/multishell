extension Task where Failure == Never {
  /// The task's value, or `nil` once the waiting task is cancelled. It runs on
  /// either way: a request's cancel never reaches a task it did not start.
  func valueUnlessCancelled() async -> Success? {
    let caller = ContinuationSlot<Success?>()
    return await withTaskCancellationHandler {
      await withCheckedContinuation { continuation in
        caller.hold(continuation)
        if Task<Never, Never>.isCancelled { caller.settle(nil) }
        Task<Void, Never> { caller.settle(await self.value) }
      }
    } onCancel: {
      caller.settle(nil)
    }
  }
}
