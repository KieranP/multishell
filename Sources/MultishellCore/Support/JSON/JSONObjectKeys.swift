import Foundation

/// Every key of every object in JSON text, in the order written, read without parsing:
/// a parse here keeps only one of a key named twice.
enum JSONObjectKeys {
  /// Which object a key is in, by the order objects open, and the key's name once
  /// escapes are decoded: two keys alike here are one key named twice.
  struct Placement: Hashable {
    let object: Int
    let name: String
  }

  struct Key {
    let placement: Placement
    /// Where the quoted key sits, quotes included.
    let byteRange: Range<Int>
  }

  static func all(in bytes: [UInt8]) -> [Key] {
    var keys: [Key] = []
    // One entry per open container: an object's number, `nil` for an array.
    var containers: [Int?] = []
    var objectsOpened = 0
    var expectsKey = false
    var index = 0
    while index < bytes.count {
      switch bytes[index] {
      case UInt8(ascii: "\""):
        let start = index
        index += 1
        while index < bytes.count, bytes[index] != UInt8(ascii: "\"") {
          index += bytes[index] == UInt8(ascii: "\\") ? 2 : 1
        }
        if expectsKey, let object = containers.last ?? nil {
          let end = min(index + 1, bytes.count)
          let placement = Placement(object: object, name: decodedKey(bytes[start..<end]))
          keys.append(Key(placement: placement, byteRange: start..<end))
          expectsKey = false
        }

      case UInt8(ascii: "{"):
        containers.append(objectsOpened)
        objectsOpened += 1
        expectsKey = true

      case UInt8(ascii: "["):
        containers.append(nil)
        expectsKey = false

      case UInt8(ascii: "}"), UInt8(ascii: "]"):
        _ = containers.popLast()
        expectsKey = false

      case UInt8(ascii: ","):
        expectsKey = (containers.last ?? nil) != nil

      default: break
      }
      index += 1
    }
    return keys
  }

  /// `quoted` runs from the opening quote to the closing one. A key left
  /// unterminated stays as spelled; the parse after this refuses the file.
  private static func decodedKey(_ quoted: ArraySlice<UInt8>) -> String {
    let isClosed = quoted.count > 1 && quoted.last == UInt8(ascii: "\"")
    let spelled = String(decoding: quoted.dropFirst().dropLast(isClosed ? 1 : 0), as: UTF8.self)
    guard isClosed, spelled.contains("\\") else { return spelled }
    let decoded = try? JSONSerialization.jsonObject(with: Data(quoted), options: .fragmentsAllowed)
    return decoded as? String ?? spelled
  }
}
