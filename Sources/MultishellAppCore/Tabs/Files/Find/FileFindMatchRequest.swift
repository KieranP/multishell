/// Where in a file tab a project search's match sits, for its find to select.
struct FileFindMatchRequest: Equatable, Sendable {
  /// What the find bar was opened on; another text typed over it drops the request.
  let text: String
  /// On disk, from 1.
  let line: Int
  /// The match's start on that line, in UTF-16 units.
  let column: Int
}
