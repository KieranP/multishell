/// An address a remote image's host resolved to. Only a public one is connected to, so a
/// page cannot reach this Mac or its network; see Docs/design/files/rendered-tabs.md.
enum ResolvedAddress: Equatable, Sendable {
  case ipv4([UInt8])
  case ipv6([UInt8])

  /// ssrf_filter's IPv4 list (github.com/arkadiyt/ssrf_filter), as of 2026-12-03.
  private static let blockedIPv4 = [
    AddressBlock([0], 8), AddressBlock([10], 8), AddressBlock([100, 64], 10),
    AddressBlock([127], 8), AddressBlock([169, 254], 16), AddressBlock([172, 16], 12),
    AddressBlock([192, 0, 0], 24), AddressBlock([192, 0, 2], 24), AddressBlock([192, 168], 16),
    AddressBlock([198, 18], 15), AddressBlock([198, 51, 100], 24),
    AddressBlock([203, 0, 113], 24), AddressBlock([224], 4), AddressBlock([240], 4),
  ]

  /// ssrf_filter's IPv6 list inside global unicast; outside it nothing is public.
  private static let blockedIPv6 = [
    AddressBlock(words: [0x2001], 32), AddressBlock(words: [0x2001, 0x0002], 48),
    AddressBlock(words: [0x2001, 0x0010], 28), AddressBlock(words: [0x2001, 0x0020], 28),
    AddressBlock(words: [0x2001, 0x0DB8], 32), AddressBlock(words: [0x2002], 16),
    AddressBlock(words: [0x3FFF], 20),
  ]
  private static let globalUnicast = AddressBlock(words: [0x2000], 3)
  private static let mappedIPv4 = AddressBlock(words: [0, 0, 0, 0, 0, 0xFFFF], 96)
  private static let nat64 = AddressBlock(words: [0x64, 0xFF9B], 96)

  /// Not this Mac, its networks, a carrier's shared range, multicast or a reserved block.
  var isPublic: Bool {
    switch self {
    case .ipv4(let bytes): Self.isPublicV4(bytes)
    case .ipv6(let bytes): Self.isPublicV6(bytes)
    }
  }

  /// What a connection is opened to.
  var text: String {
    switch self {
    case .ipv4(let bytes): bytes.map(String.init).joined(separator: ".")
    case .ipv6(let bytes): Self.v6Text(bytes)
    }
  }

  private static func isPublicV4(_ bytes: [UInt8]) -> Bool {
    bytes.count == 4 && !blockedIPv4.contains { block in block.contains(bytes) }
  }

  /// One carrying an IPv4 address, mapped or through NAT64, is as public as that address.
  private static func isPublicV6(_ bytes: [UInt8]) -> Bool {
    guard bytes.count == 16 else { return false }
    if mappedIPv4.contains(bytes) || nat64.contains(bytes) {
      return isPublicV4(Array(bytes[12...]))
    }
    return globalUnicast.contains(bytes) && !blockedIPv6.contains { block in block.contains(bytes) }
  }

  /// RFC 5952's form: lowercase, the longest run of two or more zero words as `::`.
  private static func v6Text(_ bytes: [UInt8]) -> String {
    let words = stride(from: 0, to: bytes.count - 1, by: 2).map { high in
      UInt16(bytes[high]) << 8 | UInt16(bytes[high + 1])
    }
    var longest = 0..<0
    var runStart: Int?
    for index in 0...words.count {
      let isZero = index < words.count && words[index] == 0
      if isZero, runStart == nil { runStart = index }
      if !isZero, let start = runStart {
        if index - start > longest.count { longest = start..<index }
        runStart = nil
      }
    }
    let hex = { (range: Range<Int>) in
      words[range].map { String($0, radix: 16) }.joined(separator: ":")
    }
    guard longest.count >= 2 else { return hex(0..<words.count) }
    return hex(0..<longest.lowerBound) + "::" + hex(longest.upperBound..<words.count)
  }
}
