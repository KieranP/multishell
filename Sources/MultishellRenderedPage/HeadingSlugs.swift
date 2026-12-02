/// The ids GitHub gives a page's headings, so a `#heading` link written against GitHub
/// lands here too: github-slugger's rule, a repeat taking `-1`, `-2` and on.
struct HeadingSlugs {
  private var occurrences: [String: Int] = [:]

  /// Lowercased, punctuation and symbols dropped, each space a hyphen.
  static func slug(of text: String) -> String {
    var slug = ""
    for scalar in text.lowercased().unicodeScalars {
      if scalar == " " {
        slug += "-"
      } else if scalar == "-" || isWordScalar(scalar) {
        slug.unicodeScalars.append(scalar)
      }
    }
    return slug
  }

  /// What github-slugger keeps: letters, marks, decimal and letter numbers, `_`, and any
  /// symbol Unicode calls alphabetic, such as a circled letter.
  private static func isWordScalar(_ scalar: Unicode.Scalar) -> Bool {
    if scalar.properties.isAlphabetic { return true }
    switch scalar.properties.generalCategory {
    case .nonspacingMark, .spacingMark, .enclosingMark, .decimalNumber, .letterNumber,
      .connectorPunctuation:
      return true

    default:
      return false
    }
  }

  mutating func next(for text: String) -> String {
    let original = Self.slug(of: text)
    var slug = original
    while occurrences[slug] != nil {
      let count = (occurrences[original] ?? 0) + 1
      occurrences[original] = count
      slug = "\(original)-\(count)"
    }
    occurrences[slug] = 0
    return slug
  }
}
