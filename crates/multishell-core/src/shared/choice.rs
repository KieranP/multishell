//! Which catalogue entry is in force where a project may override the
//! global choice: agents, shells and editors all follow it.

/// The project's override where it has one, else the global; `None` where
/// that is blank or the catalogue's `none_id`, whichever side said so.
pub(crate) fn effective_id<'a>(
    global: Option<&'a str>,
    project_override: Option<&'a str>,
    none_id: &str,
) -> Option<&'a str> {
    project_override
        .or(global)
        .filter(|chosen| !chosen.is_empty() && *chosen != none_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_override_beats_the_global_and_none_or_blank_means_nothing() {
        assert_eq!(effective_id(Some("a"), None, "none"), Some("a"));
        assert_eq!(effective_id(Some("a"), Some("b"), "none"), Some("b"));
        assert_eq!(effective_id(Some("a"), Some("none"), "none"), None);
        assert_eq!(effective_id(Some("a"), Some(""), "none"), None);
        assert_eq!(effective_id(None, None, "none"), None);
        assert_eq!(effective_id(Some("none"), None, "none"), None);
        assert_eq!(effective_id(Some(""), None, "none"), None);
        assert_eq!(effective_id(None, Some("b"), "none"), Some("b"));
    }
}
