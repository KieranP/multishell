import Foundation
import Synchronization
import TestScratch
import Testing

@testable import MultishellProcess

extension ProcessRunnerTests {
  @Test func forwardedOutputArrivesWhileTheChildStillRuns() async throws {
    let directory = try Scratch.directory("chunks")
    defer { try? FileManager.default.removeItem(at: directory) }
    let gate = directory.appending(path: "gate")
    let received = Mutex(Data())

    async let output = runner.capture(
      bourneShell,
      ["-c", "printf first; while [ ! -e '\(gate.path)' ]; do sleep 0.05; done; printf second"],
      in: workingDirectory,
      onStandardOutputChunk: { chunk in received.withLock { $0.append(chunk) } },
    )
    try await waitUntil { received.withLock { $0 } == Data("first".utf8) }
    FileManager.default.createFile(atPath: gate.path, contents: nil)

    #expect(try await output.standardOutputBytes.isEmpty)
    #expect(received.withLock { String(decoding: $0, as: UTF8.self) } == "firstsecond")
  }

  @Test func outputAfterAChunkTakenSlowerThanTheGraceAfterExitStillArrives() async throws {
    let received = Mutex(Data())
    let output = try await runner.capture(
      bourneShell,
      ["-c", "printf first; sleep 0.2; printf second"],
      in: workingDirectory,
      onStandardOutputChunk: { chunk in
        let isFirst = received.withLock { $0.isEmpty }
        if isFirst { Thread.sleep(forTimeInterval: 1.5) }
        received.withLock { $0.append(chunk) }
      },
    )

    #expect(output.succeeded)
    #expect(received.withLock { String(decoding: $0, as: UTF8.self) } == "firstsecond")
  }

  @Test func forwardedOutputPastAPipesBufferArrivesWhole() async throws {
    let received = Mutex(Data())
    let output = try await runner.capture(
      bourneShell,
      ["-c", "head -c 300000 /dev/zero | tr '\\0' a"],
      in: workingDirectory,
      onStandardOutputChunk: { chunk in received.withLock { $0.append(chunk) } },
    )

    #expect(output.succeeded)
    #expect(received.withLock { $0 } == Data(repeating: UInt8(ascii: "a"), count: 300_000))
  }
}
