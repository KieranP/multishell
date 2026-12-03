import Foundation
import Synchronization
import TestScratch
import Testing

@testable import MultishellAppCore

struct HostResolverTests {
  @Test func aPageOfImagesLooksUpAtMostFourHostsAtATime() async {
    let running = Mutex((now: 0, most: 0))
    let resolver = HostResolver { _ in
      running.withLock { counts in
        counts.now += 1
        counts.most = max(counts.most, counts.now)
      }
      Thread.sleep(forTimeInterval: 0.05)
      running.withLock { $0.now -= 1 }
      return [.ipv4([93, 184, 216, 34])]
    }

    await withTaskGroup(of: [ResolvedAddress].self) { group in
      for index in 0..<20 {
        group.addTask { await resolver.addresses(of: "host\(index).example") }
      }
      for await addresses in group {
        #expect(addresses == [.ipv4([93, 184, 216, 34])])
      }
    }

    #expect(running.withLock { $0.most } <= HostResolver.lookupsAtOnce)
  }

  @Test func lookupsAPageLeftBehindAreSkippedSoTheNextPageWaitsOnlyForThoseUnderWay() async throws {
    let looked = Mutex<[String]>([])
    let gate = DispatchSemaphore(value: 0)
    let resolver = HostResolver { host in
      looked.withLock { $0.append(host) }
      if host.hasPrefix("old") { gate.wait() }
      return []
    }
    let leftBehind = (0..<12).map { index in
      Task { await resolver.addresses(of: "old\(index).example") }
    }
    try await waitUntil { looked.withLock { $0.count } == HostResolver.lookupsAtOnce }

    for lookup in leftBehind { lookup.cancel() }
    for _ in leftBehind { gate.signal() }
    _ = await resolver.addresses(of: "new.example")

    #expect(looked.withLock { $0.count } == HostResolver.lookupsAtOnce + 1)
  }
}
