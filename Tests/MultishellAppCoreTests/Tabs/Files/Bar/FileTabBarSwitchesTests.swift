import Testing

@testable import MultishellAppCore

struct FileTabBarSwitchesTests {
  @Test func aBarOffersAnySwitchWhereOneOfItsThreeIsOffered() {
    let none = FileTabBarSwitches(
      offersChangeScope: false,
      offersLayout: false,
      offersRendering: false,
    )

    #expect(!none.offersAny)
    #expect(
      FileTabBarSwitches(offersChangeScope: true, offersLayout: false, offersRendering: false)
        .offersAny
    )
    #expect(
      FileTabBarSwitches(offersChangeScope: false, offersLayout: true, offersRendering: false)
        .offersAny
    )
    #expect(
      FileTabBarSwitches(offersChangeScope: false, offersLayout: false, offersRendering: true)
        .offersAny
    )
  }
}
