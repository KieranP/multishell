import MultishellCore

extension RGB {
  /// As a stylesheet writes it, alpha kept.
  var css: String { "rgba(\(red), \(green), \(blue), \(opacity))" }
}
