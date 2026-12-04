import MultishellCore

/// Where a caption under a switch greyed for want of an agent sends the reader
/// to pick one: one sentence, its place chosen by the page it sits on.
public enum AgentPickerPlace: Sendable {
  /// The page holding the picker, which points no further than up.
  case above
  /// An All Projects page apart from the picker's.
  case allProjects

  var neededCaption: String {
    switch self {
    case .above: t("settings.agent-needed-above")
    case .allProjects: t("settings.agent-needed-all-projects")
    }
  }
}
