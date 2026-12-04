import Foundation

/// An HTTP/1.1 reply as read whole off its connection: the app asks with
/// `Connection: close`, so the body runs to the end but for its length or chunks.
public struct HTTPReply: Equatable, Sendable {
  private static let headEnd = Data("\r\n\r\n".utf8)
  private static let lineEnd = Data("\r\n".utf8)
  private static let redirectStatuses: Set = [301, 302, 303, 307, 308]
  /// Heads a server may send before its reply; 101 switches protocol and ends the reply.
  private static let interimStatuses = Set(100...199).subtracting([101])

  let status: Int
  let body: Data
  private let headers: [String: String]

  /// The type without its parameters, `image/svg+xml` of `image/svg+xml; charset=utf-8`.
  var mimeType: String? {
    headers["content-type"]?.split(separator: ";").first.map { type in
      type.trimmingCharacters(in: .whitespaces).lowercased()
    }
  }

  /// `nil` for a reply with no whole head, or a body cut short of its length or chunks.
  init?(_ reply: Data) {
    guard let (status, headLines, rest) = Self.finalHead(of: reply) else { return nil }
    var headers: [String: String] = [:]
    for line in headLines {
      guard let colon = line.firstIndex(of: ":") else { continue }
      let name = line[..<colon].trimmingCharacters(in: .whitespaces).lowercased()
      headers[name] = line[line.index(after: colon)...].trimmingCharacters(in: .whitespaces)
    }
    let body: Data?
    if headers["transfer-encoding"]?.lowercased().contains("chunked") == true {
      body = Self.joiningChunks(of: rest)
    } else if let length = headers["content-length"].flatMap(Int.init) {
      body = (0...rest.count).contains(length) ? rest.prefix(length) : nil
    } else {
      body = rest
    }
    guard let body else { return nil }
    self.status = status
    self.headers = headers
    // A slice of the reply, not rebased: a copy would double the body up to the byte limit.
    self.body = body
  }

  /// The status, header lines and what follows of the head after any interim ones.
  private static func finalHead(of reply: Data) -> (Int, ArraySlice<String>, Data)? {
    var remaining = reply
    while let end = remaining.range(of: headEnd) {
      let lines = String(decoding: remaining[..<end.lowerBound], as: UTF8.self)
        .components(separatedBy: "\r\n")
      let statusWords = lines.first?.split(separator: " ") ?? []
      guard statusWords.count >= 2, statusWords[0].hasPrefix("HTTP/"),
        let status = Int(statusWords[1])
      else { return nil }
      let rest = remaining[end.upperBound...]
      guard interimStatuses.contains(status) else { return (status, lines.dropFirst(), rest) }
      remaining = rest
    }
    return nil
  }

  private static func joiningChunks(of chunked: Data) -> Data? {
    var joined = Data()
    var cursor = chunked.startIndex
    while let sizeEnd = chunked[cursor...].range(of: lineEnd) {
      let sizeLine = String(decoding: chunked[cursor..<sizeEnd.lowerBound], as: UTF8.self)
      let sizeText = sizeLine.split(separator: ";").first.map(String.init) ?? ""
      guard let size = Int(sizeText.trimmingCharacters(in: .whitespaces), radix: 16) else {
        return nil
      }
      if size == 0 { return joined }
      let start = sizeEnd.upperBound
      let remaining = chunked.distance(from: start, to: chunked.endIndex) - lineEnd.count
      guard size > 0, size <= remaining else { return nil }
      let end = chunked.index(start, offsetBy: size)
      joined.append(chunked[start..<end])
      cursor = chunked.index(end, offsetBy: lineEnd.count)
    }
    return nil
  }

  /// Where a redirect leads, resolved from the address asked.
  func redirect(from asked: URL) -> URL? {
    guard Self.redirectStatuses.contains(status), let location = headers["location"] else {
      return nil
    }
    return URL(string: location, relativeTo: asked)?.absoluteURL
  }
}
