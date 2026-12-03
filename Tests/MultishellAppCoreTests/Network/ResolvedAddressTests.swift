import Testing

@testable import MultishellAppCore

struct ResolvedAddressTests {
  private func v4(_ bytes: UInt8...) -> ResolvedAddress {
    .ipv4(bytes)
  }

  private func v6(_ words: [UInt16]) -> ResolvedAddress {
    .ipv6(words.flatMap { [UInt8($0 >> 8), UInt8($0 & 0xFF)] })
  }

  @Test func onlyAnInternetAddressIsPublic() {
    #expect(v4(140, 82, 112, 3).isPublic)
    #expect(v4(172, 15, 0, 1).isPublic)
    #expect(v4(172, 32, 0, 1).isPublic)
    #expect(v4(100, 63, 0, 1).isPublic)
    for local in [
      v4(127, 0, 0, 1), v4(0, 0, 0, 0), v4(10, 1, 2, 3), v4(172, 16, 0, 1), v4(172, 31, 255, 1),
      v4(192, 168, 1, 1), v4(169, 254, 0, 1), v4(100, 64, 0, 1), v4(224, 0, 0, 1),
      v4(255, 255, 255, 255), v4(198, 18, 0, 1),
    ] {
      #expect(!local.isPublic, "\(local.text)")
    }
  }

  @Test func anIPv6AddressIsPublicOnlyInGlobalUnicastOrWhereTheIPv4ItCarriesIs() {
    #expect(v6([0x2606, 0x4700, 0, 0, 0, 0, 0, 0x1111]).isPublic)
    #expect(v6([0, 0, 0, 0, 0, 0xFFFF, 0x8C52, 0x7003]).isPublic)
    for local in [
      v6([0, 0, 0, 0, 0, 0, 0, 1]), v6([0, 0, 0, 0, 0, 0, 0, 0]),
      v6([0xFD00, 0, 0, 0, 0, 0, 0, 1]), v6([0xFE80, 0, 0, 0, 0, 0, 0, 1]),
      v6([0xFF02, 0, 0, 0, 0, 0, 0, 1]), v6([0x2001, 0x0DB8, 0, 0, 0, 0, 0, 1]),
      v6([0, 0, 0, 0, 0, 0xFFFF, 0x7F00, 0x0001]), v6([0x64, 0xFF9B, 0, 0, 0, 0, 0x0A00, 1]),
    ] {
      #expect(!local.isPublic, "\(local.text)")
    }
  }

  @Test(arguments: [[192, 0, 2, 1], [198, 51, 100, 1], [203, 0, 113, 1], [240, 0, 0, 1]])
  func anIPv4BlockSsrfFilterRefusesIsNotPublic(bytes: [UInt8]) {
    #expect(!ResolvedAddress.ipv4(bytes).isPublic)
  }

  @Test(
    arguments: [
      [0x2001, 0, 0, 0, 0, 0, 0, 1], [0x2001, 2, 0, 0, 0, 0, 0, 1],
      [0x2001, 0x10, 0, 0, 0, 0, 0, 1],
      [0x2001, 0x20, 0, 0, 0, 0, 0, 1], [0x2002, 0x7F00, 1, 0, 0, 0, 0, 1],
      [0x3FFF, 0, 0, 0, 0, 0, 0, 1], [0x5F00, 0, 0, 0, 0, 0, 0, 1],
    ] as [[UInt16]]
  )
  func anIPv6BlockSsrfFilterRefusesIsNotPublic(words: [UInt16]) {
    #expect(!v6(words).isPublic)
  }

  @Test func theTextIsWhatAConnectionIsOpenedTo() {
    #expect(v4(140, 82, 112, 3).text == "140.82.112.3")
    #expect(v6([0x2606, 0x4700, 0, 0, 0, 0, 0, 0x1111]).text == "2606:4700::1111")
  }
}
