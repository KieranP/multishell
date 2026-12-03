import MultishellAppCore

/// A rendered Markdown page's code blocks, each read alone in the language its fence names;
/// blocking, so callers run it off the main thread. One page's blocks share one highlighter.
public struct CodeBlockHighlighter {
  private var cache = HighlightPassCache()

  public init() {}

  /// Runs in text order that do not overlap, in UTF-16 units of `code`; none where the fence
  /// names no grammar here.
  public mutating func runs(in code: String, fenceName: String) -> [HighlightSpan] {
    guard let language = HighlightLanguage.language(forCodeFence: fenceName) else { return [] }
    let prefix = FencedPHPOpening.prefix(for: language) { code.hasPrefix("<?") }
    let shift = prefix.utf16.count
    let length = code.utf16.count
    let spans = SyntaxHighlighter.shared.spans(
      in: prefix + code,
      language: language,
      cache: &cache,
    )
    .compactMap { span -> HighlightSpan? in
      let range = (span.range.lowerBound - shift)..<(span.range.upperBound - shift)
      let clamped = range.clamped(to: 0..<length)
      return clamped.isEmpty ? nil : HighlightSpan(range: clamped, role: span.role)
    }
    return HighlightSpan.nonOverlappingRuns(spans, length: length)
  }
}
