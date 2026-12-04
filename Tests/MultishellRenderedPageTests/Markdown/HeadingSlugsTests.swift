import Testing

@testable import MultishellRenderedPage

struct HeadingSlugsTests {
  @Test func aSlugIsLowercasedWithPunctuationDroppedAndSpacesHyphened() {
    #expect(HeadingSlugs.slug(of: "Running Locally") == "running-locally")
    #expect(HeadingSlugs.slug(of: "What's new? (v2.0)") == "whats-new-v20")
    #expect(HeadingSlugs.slug(of: "snake_case and kebab-case") == "snake_case-and-kebab-case")
    #expect(HeadingSlugs.slug(of: "Café über") == "café-über")
  }

  @Test func aSlugDropsOtherNumbersAndKeepsAlphabeticSymbolsAsGitHubSluggerDoes() {
    #expect(HeadingSlugs.slug(of: "Step ² setup") == "step--setup")
    #expect(HeadingSlugs.slug(of: "Ⓐ grade") == "ⓐ-grade")
  }

  @Test func aRepeatTakesTheNextFreeNumberAsGitHubSluggerDoes() {
    var slugs = HeadingSlugs()

    #expect(slugs.next(for: "Usage") == "usage")
    #expect(slugs.next(for: "Usage") == "usage-1")
    #expect(slugs.next(for: "Usage 1") == "usage-1-1")
    #expect(slugs.next(for: "Usage") == "usage-2")
  }
}
