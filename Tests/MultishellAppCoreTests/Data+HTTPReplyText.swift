import Foundation

extension Data {
  /// A server's reply as it comes over the wire, from a head written with plain newlines.
  static func httpReply(_ head: String, _ body: String = "") -> Data {
    Data((head.replacingOccurrences(of: "\n", with: "\r\n") + "\r\n\r\n" + body).utf8)
  }
}
