import MultishellAppCore

/// PHP's grammar reads all before `<?php` as HTML, and a fence usually leaves it out.
enum FencedPHPOpening {
  /// What to read before a fenced body: `<?php ` where a PHP body opens with no tag.
  static func prefix(for language: HighlightLanguage, opensWithTag: () -> Bool) -> String {
    language == .php && !opensWithTag() ? "<?php " : ""
  }
}
