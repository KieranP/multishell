import Foundation
import Testing

@testable import MultishellCore

struct StringLastRepeatedKeyKeptTests {
  private func parsed(_ json: String) throws -> NSDictionary {
    try #require(
      JSONSerialization.jsonObject(with: Data(json.keepingLastOfRepeatedKeys.utf8))
        as? NSDictionary
    )
  }

  @Test func aKeyNamedTwiceInOneObjectReadsAsItsLastValue() throws {
    let object = try parsed(#"{"a":1,"b":2,"a":3}"#)

    #expect(object["a"] as? Int == 3)
    #expect(object["b"] as? Int == 2)
  }

  @Test func oneKeyInTwoObjectsIsNoRepeat() throws {
    let json = #"{"a":{"x":1},"b":{"x":2}}"#

    #expect(json.keepingLastOfRepeatedKeys == json)
  }

  @Test func aKeySpelledWithAnEscapeIsTheSameKey() throws {
    let object = try parsed(#"{"a":1,"\u0061":2}"#)

    #expect(object["a"] as? Int == 2)
  }
}
