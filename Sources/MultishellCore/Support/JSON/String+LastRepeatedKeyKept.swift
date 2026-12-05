extension String {
  /// JSON with every earlier copy of a key named twice renamed apart, so JSONSerialization,
  /// which keeps the first, reads the last as an agent's `JSON.parse` does.
  var keepingLastOfRepeatedKeys: String {
    let bytes = Array(utf8)
    let keys = JSONObjectKeys.all(in: bytes)
    var last: [JSONObjectKeys.Placement: Range<Int>] = [:]
    for key in keys { last[key.placement] = key.byteRange }
    let earlier = keys.filter { key in last[key.placement] != key.byteRange }
    guard !earlier.isEmpty else { return self }
    var kept: [UInt8] = []
    var copied = 0
    for (number, key) in earlier.enumerated() {
      kept += bytes[copied..<key.byteRange.lowerBound]
      kept += Array(#""\u0000repeated \#(number)""#.utf8)
      copied = key.byteRange.upperBound
    }
    kept += bytes[copied...]
    return String(decoding: kept, as: UTF8.self)
  }
}
