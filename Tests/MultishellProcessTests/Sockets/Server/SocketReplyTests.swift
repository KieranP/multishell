import Foundation
import TestScratch
import Testing

@testable import MultishellProcess

@Suite(.serialized)
struct SocketReplyTests {
  private func server(
    _ tag: String,
    onLine: @escaping @Sendable (String, SocketReplyChannel) -> Void,
  ) throws -> (server: UnixSocketServer, socket: URL) {
    let socket = Scratch.socketPath(tag)
    let server = UnixSocketServer(path: socket)
    server.onLine = onLine
    try server.start()
    return (server, socket)
  }

  @Test func anAnswerSentAfterTheClientsEOFStillReachesIt() throws {
    let (server, socket) = try server("rep") { line, channel in
      let reply = channel.open()
      let delayed = DispatchQueue(label: "ms-test-delayed-reply")
      delayed.asyncAfter(deadline: .now() + .milliseconds(200)) {
        reply?.send("answer to \(line)\n")
      }
    }
    defer {
      server.stop()
      Scratch.removeSocket(socket)
    }

    let answer = try UnixSocketClient.request("ping\n", to: socket, timeout: .seconds(10))

    #expect(answer == "answer to ping\n")
  }

  @Test func aProgramStartedWhileAnAnswerIsPendingDoesNotHoldItOpen() throws {
    let started = Recorder<InheritingSpawn>()
    let (server, socket) = try server("rep") { _, channel in
      let reply = channel.open()
      if let shell = InheritingSpawn(["/bin/sleep", "30"]) { started.record(shell) }
      reply?.send("answer\n")
    }
    defer {
      server.stop()
      Scratch.removeSocket(socket)
    }

    let answer = try UnixSocketClient.request("ping\n", to: socket, timeout: .seconds(5))

    #expect(answer == "answer\n")
    #expect(started.received.count == 1)
  }

  @Test func anAnswerLongerThanTheSocketBufferArrivesWhole() throws {
    let long = String(repeating: "x", count: 1_000_000) + "\n"
    let (server, socket) = try server("rep") { _, channel in channel.open()?.send(long) }
    defer {
      server.stop()
      Scratch.removeSocket(socket)
    }

    let answer = try UnixSocketClient.request("ping\n", to: socket, timeout: .seconds(10))

    #expect(answer.count == long.count)
  }

  @Test func twoAnswersOnOneConnectionArriveEachWholeRatherThanInterleaved() throws {
    let (server, socket) = try server("rep") { line, channel in
      channel.open()?.send(String(repeating: line, count: 1_000_000) + "\n")
    }
    defer {
      server.stop()
      Scratch.removeSocket(socket)
    }

    for _ in 0..<5 {
      let answer = try slowlyRead("a\nb\n", from: socket)

      let lines = answer.split(separator: "\n")
      #expect(lines.count == 2)
      #expect(Set(lines.map { Set($0) }) == [["a"], ["b"]])
    }
  }

  private func slowlyRead(_ text: String, from socket: URL) throws -> String {
    let descriptor = try UnixSocket.newSocket(reportingAs: socket.path)
    defer { close(descriptor) }
    try UnixSocket.connectSocket(descriptor, to: socket.path)
    _ = Array(text.utf8).withUnsafeBufferPointer { write(descriptor, $0.baseAddress, $0.count) }
    shutdown(descriptor, SHUT_WR)
    var answer: [UInt8] = []
    var chunk = [UInt8](repeating: 0, count: 1024)
    while true {
      let count = read(descriptor, &chunk, chunk.count)
      guard count > 0 else { break }
      answer += chunk[0..<count]
      usleep(20)
    }
    return String(decoding: answer, as: UTF8.self)
  }

  @Test func aListenerThatNeverOpensAReplyGivesAnEmptyAnswer() throws {
    let (server, socket) = try server("rep") { _, _ in }
    defer {
      server.stop()
      Scratch.removeSocket(socket)
    }

    #expect(try UnixSocketClient.request("ping\n", to: socket, timeout: .seconds(10)) == "")
  }

  @Test func aReplyDroppedUnsentClosesTheConnectionAsNoAnswer() throws {
    let (server, socket) = try server("rep") { _, channel in _ = channel.open() }
    defer {
      server.stop()
      Scratch.removeSocket(socket)
    }

    #expect(try UnixSocketClient.request("ping\n", to: socket, timeout: .seconds(10)) == "")
  }

  @Test func aReplyHeldOpenRunsTheClientOutOfTimeRatherThanHangingIt() throws {
    let held = Recorder<SocketReply>()
    let (server, socket) = try server("rep") { _, channel in
      if let reply = channel.open() { held.record(reply) }
    }
    defer {
      server.stop()
      Scratch.removeSocket(socket)
    }

    let failure = #expect(throws: SocketNoAnswer.self) {
      try UnixSocketClient.request("ping\n", to: socket, timeout: .seconds(1))
    }

    #expect(failure?.timeout == .seconds(1))
    #expect(held.received.count == 1)
  }

  @Test func anAnswerReadSlowerThanTheTimeoutButNeverStalledArrivesWhole() throws {
    var pair: [Int32] = [0, 0]
    try #require(socketpair(AF_UNIX, SOCK_STREAM, 0, &pair) == 0)
    defer { close(pair[1]) }
    DescriptorFlags.setNonBlocking(pair[0])
    var sendBuffer: Int32 = 4_096
    let bufferSize = socklen_t(MemoryLayout<Int32>.size)
    try #require(setsockopt(pair[0], SOL_SOCKET, SO_SNDBUF, &sendBuffer, bufferSize) == 0)
    let long = String(repeating: "x", count: 48 * 1_024)
    let stallTimeout = Duration.milliseconds(400)
    let reply = SocketReply(descriptor: pair[0], stallTimeout: stallTimeout)
    let started = ContinuousClock.now

    reply.send(long)
    var received = 0
    var chunk = [UInt8](repeating: 0, count: 4_096)
    while true {
      let count = Darwin.read(pair[1], &chunk, chunk.count)
      if count <= 0 { break }
      received += count
      Thread.sleep(forTimeInterval: 0.05)
    }

    try #require(started.duration(to: .now) > stallTimeout, "read for longer than the timeout")
    #expect(received == long.utf8.count)
  }

  @Test func aWatchedReplySaysItsClientHungUpButNotThatItFinishedWriting() throws {
    var pair: [Int32] = [0, 0]
    try #require(socketpair(AF_UNIX, SOCK_STREAM, 0, &pair) == 0)
    let reply = SocketReply(descriptor: pair[0])
    let hungUp = DispatchSemaphore(value: 0)
    reply.watchForHangUp { hungUp.signal() }

    shutdown(pair[1], SHUT_WR)
    #expect(hungUp.wait(timeout: .now() + .milliseconds(600)) == .timedOut)
    close(pair[1])

    #expect(hungUp.wait(timeout: .now() + 5) == .success)
  }

  @Test func aClientThatStopsReadingHoldsUpNoOtherAnswer() async throws {
    let long = String(repeating: "x", count: 4_000_000) + "\n"
    let answered = Recorder<String>()
    let (server, socket) = try server("rep") { line, channel in
      channel.open()?.send(line.hasPrefix("stuck") ? long : "quick\n")
      answered.record(line)
    }
    defer {
      server.stop()
      Scratch.removeSocket(socket)
    }
    let stuck = try UnixSocket.newSocket(reportingAs: socket.path)
    defer { close(stuck) }
    try UnixSocket.connectSocket(stuck, to: socket.path)
    _ = "stuck\n".withCString { Darwin.write(stuck, $0, 6) }
    try await waitUntil({ !answered.received.isEmpty }, seconds: 5)
    try #require(!answered.received.isEmpty, "the stuck answer is under way")
    let started = ContinuousClock.now

    let answer = try UnixSocketClient.request("ping\n", to: socket, timeout: .seconds(10))

    #expect(answer == "quick\n")
    #expect(started.duration(to: .now) < .seconds(2))
  }
}
