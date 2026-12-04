import Foundation
import Testing

@testable import MultishellHighlight

@Suite
struct FormatPatchGrammarInputTests {
  private static let email = """
    From 0123456789abcdef0123456789abcdef01234567 Mon Sep 17 00:00:00 2001
    Subject: [PATCH] Fix

    - Fix the parser
    ---
    diff --git a/a b/a
    -old

    """

  @Test func anEmailsHeadIsBlankedUpToItsFirstDiffLineAtTheSameLength() {
    let blanked = FormatPatchGrammarInput.text(from: Self.email)
    let lines = blanked.split(separator: "\n", omittingEmptySubsequences: false)

    #expect(blanked.utf16.count == Self.email.utf16.count)
    #expect(lines[..<5].allSatisfy { $0.allSatisfy { $0 == " " } })
    #expect(lines[5] == "diff --git a/a b/a")
    #expect(lines[6] == "-old")
  }

  @Test func eachEmailOfASeriesHasItsHeadBlanked() {
    let series = Self.email + Self.email
    let blanked = FormatPatchGrammarInput.text(from: series)

    #expect(!blanked.contains("Fix the parser"))
    #expect(blanked.components(separatedBy: "-old").count == 3)
  }

  @Test func anEmailsSignatureIsBlankedAndTheHunkBeforeItKept() {
    let signed = Self.email + "-- \n2.43.0\n\n"
    let lines = FormatPatchGrammarInput.text(from: signed)
      .split(separator: "\n", omittingEmptySubsequences: false)

    #expect(lines[6] == "-old")
    #expect(lines[8...].allSatisfy { $0.allSatisfy { $0 == " " } })
  }

  @Test(arguments: ["-- \n+new\n", "-- \n\n+new\n", "-- \r\n\r\n+new\r\n", "-- \n"])
  func aRemovedDashLineInsideAHunkIsKept(hunkEnd: String) {
    let email = Self.email.replacingOccurrences(of: "-old\n", with: "-old\n" + hunkEnd)

    #expect(FormatPatchGrammarInput.text(from: email).hasSuffix("-old\n" + hunkEnd))
  }

  @Test func aRemovedDashLineEndingAnUnsignedEmailOfASeriesIsKept() {
    let unsigned = Self.email.replacingOccurrences(of: "-old\n", with: "-old\n-- \n")
    let blanked = FormatPatchGrammarInput.text(from: unsigned + Self.email)

    #expect(blanked.contains("-old\n-- \n"))
  }

  @Test func aMessageLineStartingWithDiffKeepsTheHeadBlanked() {
    let email = Self.email.replacingOccurrences(
      of: "\n- Fix the parser",
      with: "\ndiff output now sorts paths\n- Fix the parser",
    )

    #expect(!FormatPatchGrammarInput.text(from: email).contains("Fix the parser"))
  }

  @Test func anEmailWithWindowsLineEndingsHasItsHeadBlanked() {
    let email = Self.email.replacingOccurrences(of: "\n", with: "\r\n")

    #expect(!FormatPatchGrammarInput.text(from: email).contains("Fix the parser"))
  }

  @Test func aCoverLetterWithNoDiffIsBlankedWhole() {
    let letter = """
      From 0000000000000000000000000000000000000000 Mon Sep 17 00:00:00 2001
      Subject: [PATCH 0/2] Parser fixes

      - fixes the parser
      -- \n2.43.0

      """

    #expect(FormatPatchGrammarInput.text(from: letter).allSatisfy { $0 == " " || $0 == "\n" })
  }

  @Test(arguments: ["2.56.1", "2.54.0 (Apple Git-157)"])
  func anAttachedPatchsClosingBoundaryIsBlankedAndItsHunkKept(gitVersion: String) {
    let attached = Self.email + "\n--------------\(gitVersion)--\n\n"
    let blanked = FormatPatchGrammarInput.text(from: attached)

    #expect(blanked.contains("-old\n"))
    #expect(!blanked.contains(gitVersion))
  }

  @Test func aRemovedLineOfDashesAndAVersionInsideAHunkIsKept() {
    let email = Self.email.replacingOccurrences(
      of: "-old\n",
      with: "--------------1.2.0\n-old\n+new\n",
    )

    #expect(
      FormatPatchGrammarInput.text(from: email).hasSuffix("--------------1.2.0\n-old\n+new\n")
    )
  }

  @Test func aRemovedRuleOfDashesInsideAHunkIsKept() {
    let email = Self.email.replacingOccurrences(of: "-old\n", with: "-old\n---------------\n")

    #expect(FormatPatchGrammarInput.text(from: email).hasSuffix("-old\n---------------\n"))
  }

  @Test func aMailboxWithNoGitDiffIsGivenUnchanged() {
    let mailbox = "From jane Tue Mar  4 10:00:00 2025\n\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n"

    #expect(FormatPatchGrammarInput.text(from: mailbox) == mailbox)
  }

  @Test(arguments: ["--- a/x\n+++ b/x\n@@ -1 +1 @@\n- Fix\n", "diff --git a/x b/x\n-From here\n"])
  func aDiffThatIsNoEmailIsGivenUnchanged(diff: String) {
    #expect(FormatPatchGrammarInput.text(from: diff) == diff)
  }
}
