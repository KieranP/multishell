import GhosttyKit

/// The contents libghostty hands a clipboard callback, read for their text.
enum GhosttyClipboardContents {
  static let textMime = "text/plain"

  /// The plain text among clipboard contents, copied out of libghostty's
  /// buffers, which live only for the callback.
  static func plainText(in contents: UnsafeBufferPointer<ghostty_clipboard_content_s>) -> String? {
    contents.lazy.compactMap { content -> String? in
      guard String(cString: content.mime) == textMime else { return nil }
      return String(
        decoding: UnsafeRawBufferPointer(start: content.data, count: content.len),
        as: UTF8.self,
      )
    }.first
  }

  /// The contents a reply to a paste hands libghostty: none without text, else
  /// every byte, as Ghostty's paste turns a NUL into a space where a C string ends.
  static func withReply<Result>(
    text: String?,
    _ body: (UnsafeBufferPointer<ghostty_clipboard_content_s>) -> Result,
  ) -> Result {
    guard let text else { return body(UnsafeBufferPointer(start: nil, count: 0)) }
    // A C string past its NUL still holds the rest of the text, so the length carries it.
    return textMime.withCString { mime in
      text.withCString { data in
        let content = [ghostty_clipboard_content_s(mime: mime, data: data, len: text.utf8.count)]
        return content.withUnsafeBufferPointer(body)
      }
    }
  }

  /// A copy's text, `nil` for one to the selection clipboard or one Ghostty wants
  /// confirmed, which the app refuses as it refuses a program's read Ghostty would ask about.
  static func textToWrite(
    _ contents: UnsafeBufferPointer<ghostty_clipboard_content_s>,
    at location: ghostty_clipboard_e,
    needsConfirming: Bool,
  ) -> String? {
    guard location == GHOSTTY_CLIPBOARD_STANDARD, !needsConfirming else { return nil }
    return plainText(in: contents)
  }
}
