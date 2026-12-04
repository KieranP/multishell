import Foundation
import Synchronization

/// Collects one pipe to EOF without blocking a thread, or hands each chunk to
/// `onChunk` as it arrives, keeping none.
final class PipeBuffer: Sendable {
  private let state = Mutex<(buffer: Data, finished: Bool)>((Data(), false))
  private let handle: FileHandle
  private let group: DispatchGroup
  private let onChunk: (@Sendable (Data) -> Void)?
  /// Hands chunks to `onChunk` in order off the reading thread, so a slow taker
  /// never outlasts the grace after exit and has the rest dropped.
  private let delivery: DispatchQueue?

  var collected: Data {
    state.withLock { $0.buffer }
  }

  init(_ reading: FileHandle, group: DispatchGroup, onChunk: (@Sendable (Data) -> Void)? = nil) {
    handle = reading
    self.group = group
    self.onChunk = onChunk
    delivery = onChunk.map { _ in DispatchQueue(label: "PipeBuffer.delivery") }
    group.enter()
    // Weak, as Foundation drops a cleared handler later on its own queue. The
    // run holds the buffer until it has read it.
    handle.readabilityHandler = { [weak self] handle in
      let chunk = handle.availableData
      if chunk.isEmpty {
        self?.finish()
      } else {
        self?.append(chunk)
      }
    }
  }

  private func append(_ chunk: Data) {
    // Under the lock, so no chunk reaches `onChunk` after the pipe is finished.
    state.withLock { state in
      guard !state.finished else { return }
      if let onChunk, let delivery {
        delivery.async { onChunk(chunk) }
      } else {
        state.buffer.append(chunk)
      }
    }
  }

  /// Stops reading and counts the pipe as drained. Only the first call to
  /// this or `finishLeavingItOpen` does anything.
  func finish() {
    guard markFinished() else { return }
    handle.readabilityHandler = nil
    leaveOnceDelivered()
  }

  /// Counts the pipe as drained while a descendant still holds its write end,
  /// reading on and dropping what comes until EOF.
  func finishLeavingItOpen() {
    guard markFinished() else { return }
    // The handler holds the read end open: closing it killed a hook's
    // backgrounded server with SIGPIPE at its next line.
    let handle = handle
    handle.readabilityHandler = { _ in
      if handle.availableData.isEmpty { handle.readabilityHandler = nil }
    }
    leaveOnceDelivered()
  }

  /// After every chunk taken before the finish, so the run never ends ahead of one.
  private func leaveOnceDelivered() {
    if let delivery {
      delivery.async { [group] in group.leave() }
    } else {
      group.leave()
    }
  }

  private func markFinished() -> Bool {
    state.withLock { state in
      defer { state.finished = true }
      return !state.finished
    }
  }

  /// For a child that never started: stop waiting and release the pipe.
  func cancel() {
    finish()
    try? handle.close()
  }
}
