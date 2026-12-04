import CoreServices
import Foundation
import TestScratch
import Testing

@testable import MultishellAppCore

@Suite
struct FileEventBatchReceiverTests {
  @Test func anEventCoalescedOverASubtreeCountsEveryWatchedDirectoryAsChanged() throws {
    let root = try Scratch.directory("watched")
    defer { Scratch.remove(root) }
    let watched = WatchedDirectories([root])
    let real = try #require(watched.realPaths.first)
    let reported = Recorder<[URL]>()
    let receiver = FileEventBatchReceiver(watched: watched) { urls in
      reported.record(urls)
    }

    receiver.receive(
      ["\(real)/src"],
      flags: [FSEventStreamEventFlags(kFSEventStreamEventFlagMustScanSubDirs)],
    )

    #expect(Array(reported.received.joined()) == watched.directories)
  }
}
