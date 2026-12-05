import Foundation

extension String {
  /// As a case-blind APFS volume compares names: `ß` meets `SS`, where `lowercased()` keeps it.
  public var caseFolded: String { folding(options: .caseInsensitive, locale: nil) }
}
