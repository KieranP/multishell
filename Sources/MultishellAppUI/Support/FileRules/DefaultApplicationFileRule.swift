import UniformTypeIdentifiers

/// Which files a click hands to the app the desktop opens them with, never a file tab;
/// see Docs/design/files/rendered-tabs.md.
enum DefaultApplicationFileRule {
  static func opensInDefaultApplication(_ type: UTType?) -> Bool {
    type?.conforms(to: .pdf) == true
  }
}
