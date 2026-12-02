import Testing

@testable import MultishellGitKit

@Suite
struct GitModulesParserTests {
  @Test func eachSubmodulesPathIsRead() {
    let text = """
      [submodule "lib"]
      \tpath = vendor/lib
      \turl = https://example.com/lib.git
      [submodule "docs"]
      \tpath=site/docs
      """

    #expect(GitModulesParser.submodulePaths(in: text) == ["vendor/lib", "site/docs"])
  }

  @Test func aQuotedPathIsReadWithoutItsQuotesAndEscapes() {
    let text = "\tpath = \"vendor/my lib\"\n\tpath = \"say \\\"hi\\\"\"\n"

    #expect(GitModulesParser.submodulePaths(in: text) == ["vendor/my lib", "say \"hi\""])
  }

  @Test func aCommentAfterThePathIsNotPartOfIt() {
    let text = "\tpath = vendor/lib ; pinned\n\tpath = \"docs#1\" # site\n"

    #expect(GitModulesParser.submodulePaths(in: text) == ["vendor/lib", "docs#1"])
  }

  @Test func theKeyIsReadInAnyCase() {
    #expect(GitModulesParser.submodulePaths(in: "\tPATH = vendor/lib\n") == ["vendor/lib"])
  }

  @Test func aFileNamingNoPathGivesNone() {
    #expect(GitModulesParser.submodulePaths(in: "[submodule \"x\"]\n\turl = u\n").isEmpty)
  }
}
