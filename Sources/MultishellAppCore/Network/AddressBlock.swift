/// A CIDR block, its leading bits given as bytes.
struct AddressBlock: Sendable {
  private let prefixBytes: [UInt8]
  private let length: Int

  /// Bytes left off the prefix are zero, `[10]` of 10.0.0.0/8.
  init(_ prefix: [UInt8], _ length: Int) {
    prefixBytes = prefix + Array(repeating: 0, count: max(0, (length + 7) / 8 - prefix.count))
    self.length = length
  }

  /// IPv6 blocks are written as their 16-bit words, as in the RFCs.
  init(words: [UInt16], _ length: Int) {
    self.init(words.flatMap { word in [UInt8(word >> 8), UInt8(word & 0xFF)] }, length)
  }

  func contains(_ address: [UInt8]) -> Bool {
    let wholeBytes = length / 8
    guard address.count >= (length + 7) / 8,
      address.prefix(wholeBytes).elementsEqual(prefixBytes.prefix(wholeBytes))
    else { return false }
    let spareBits = length % 8
    guard spareBits > 0 else { return true }
    let mask = UInt8(0xFF) << (8 - spareBits)
    return address[wholeBytes] & mask == prefixBytes[wholeBytes] & mask
  }
}
