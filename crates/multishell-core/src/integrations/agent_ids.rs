//! The agent ids a state file may hold besides the catalogue's own: the
//! choices that name no agent, and those of agents an earlier build offered.

use crate::shared::choice;

/// A project override meaning "no agent here" while the global says
/// otherwise. A global of `None` means the same.
pub const NONE_ID: &str = "none";
/// The command the user typed in settings, run as written.
pub const CUSTOM_ID: &str = "custom";
/// Agents an earlier build offered, which a state file may still name.
pub(crate) const RETIRED_IDS: [&str; 2] = ["aider", "cursor-agent"];

/// The id in force for a project: its override where it has one, else the
/// global. `None` means no agent, whichever side said so.
pub(crate) fn effective_id<'a>(
    global: Option<&'a str>,
    project_override: Option<&'a str>,
) -> Option<&'a str> {
    choice::effective_id(global, project_override, NONE_ID)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_override_beats_the_global_and_none_means_no_agent() {
        assert_eq!(effective_id(Some("claude"), None), Some("claude"));
        assert_eq!(effective_id(Some("claude"), Some("codex")), Some("codex"));
        assert_eq!(effective_id(Some("claude"), Some("none")), None);
        assert_eq!(effective_id(None, None), None);
        assert_eq!(effective_id(Some("none"), None), None);
        assert_eq!(effective_id(Some(""), None), None);
        assert_eq!(effective_id(None, Some("codex")), Some("codex"));
    }
}
