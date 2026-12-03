import Foundation
import Testing

@testable import MultishellHighlight

@Suite
struct PatchDescriptionGrammarInputTests {
  @Test func aDescriptionsBulletsAndRulesAboveTheFirstGitDiffAreBlankedAtTheSameLength() {
    let patch = "Fix the parser\n\n- handle CRLF\n---\n+ note\n\ndiff --git a/x b/x\n-old\n+new\n"
    let blanked = PatchDescriptionGrammarInput.text(from: patch)

    #expect(blanked.utf16.count == patch.utf16.count)
    #expect(blanked.hasPrefix("Fix the parser\n\n             \n   \n      \n\ndiff --git"))
    #expect(blanked.hasSuffix("-old\n+new\n"))
  }

  @Test func aQuiltPatchsDescriptionIsBlankedAboveItsFileHeaders() {
    let patch = "Fix\n- item\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n"

    #expect(
      PatchDescriptionGrammarInput.text(from: patch)
        == "Fix\n      \n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n"
    )
  }

  @Test func aDescriptionLineStartingWithTheWordDiffIsNoFile() {
    let patch = "Fix\ndiff output is sorted\n- item\n--- a/x\n+++ b/x\n-old\n"

    #expect(
      PatchDescriptionGrammarInput.text(from: patch)
        == "Fix\ndiff output is sorted\n      \n--- a/x\n+++ b/x\n-old\n"
    )
  }

  @Test(arguments: [
    "-old\n+new\n", "--- a/x\n+++ b/x\n-old\n",
    "commit 0123\nAuthor: A\n\n    - item\n\ndiff --git a/x b/x\n-old\n",
  ])
  func aDiffWithNoLineMisreadAboveItsFirstFileIsGivenUnchanged(diff: String) {
    #expect(PatchDescriptionGrammarInput.text(from: diff) == diff)
  }
}
