import Foundation
import Testing

@testable import MultishellCore

struct GeminiTrustedFoldersTests {
  @Test func aRuleSpelledWithEscapesFirstKeepsItsFirstPlace() throws {
    let rules = try #require(
      GeminiTrustedFolders(
        text: #"{"\/x\/a":"DO_NOT_TRUST","/x/b":"DO_NOT_TRUST","/x/a":"TRUST_PARENT"}"#
      )
    )

    #expect(rules.trusts("/x/b/c"))
  }

  @Test func anEarlierRepeatOfARuleTrustsNothingOfItsOwn() throws {
    let rules = try #require(
      GeminiTrustedFolders(
        text: #"{"/elsewhere/repo":"TRUST_PARENT","/elsewhere/repo":"DO_NOT_TRUST"}"#
      )
    )

    #expect(!rules.trusts(FileManager.default.currentDirectoryPath))
    #expect(!rules.trusts("/elsewhere/repo"))
  }
}
