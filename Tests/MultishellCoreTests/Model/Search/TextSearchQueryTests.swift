import Foundation
import Testing

@testable import MultishellCore

@Suite
struct TextSearchQueryTests {
  @Test func aPathStartingWithABangBecomesAnExclude() {
    let query = TextSearchQuery(text: "x", paths: " src/  !*.test.js ! ")

    #expect(query.pathspecs == ["src/", ":(exclude)*.test.js"])
  }

  @Test func aFieldWrittenOddlyCostsThatFieldAlone() throws {
    let json = Data(#"{"text":"marker","matchesCase":"yes","paths":"src/"}"#.utf8)

    let query = try JSONDecoder().decode(TextSearchQuery.self, from: json)

    #expect(query == TextSearchQuery(text: "marker", paths: "src/"))
  }
}
