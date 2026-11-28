import Testing

@testable import MultishellAppCore

@Suite
struct SharedSettingsTrustLinesTests {
  @Test func eachSectionNamesOnlyWhatItTakesFromTheFile() throws {
    let create = try #require(SharedSettingsTrustLines(section: .hooksCreate))
    let delete = try #require(SharedSettingsTrustLines(section: .hooksDelete))
    let environment = try #require(SharedSettingsTrustLines(section: .hooksEnvironment))
    let actions = try #require(SharedSettingsTrustLines(section: .actions))

    #expect(create.trusted == "Its hooks and file lists are used where yours are blank.")
    for lines in [delete, environment] {
      #expect(lines.trusted == "Its hooks are used where yours are blank.")
      let words = [lines.trusted, lines.untrusted, lines.info]
      #expect(!words.contains { $0.contains("file lists") })
    }
    #expect(actions.trusted == "Its actions run beside the ones added here.")
  }

  @Test func theEnvironmentSectionSaysNothingIsGreyedBelowIt() throws {
    let environment = try #require(SharedSettingsTrustLines(section: .hooksEnvironment))
    #expect(!environment.untrusted.contains("below"))
  }

  @Test func aSectionTakingNothingFromTheFileHasNoLines() {
    #expect(SharedSettingsTrustLines(section: .terminal) == nil)
  }
}
