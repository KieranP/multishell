use super::value::parse_flags;

/// `shell-integration-features`, passed to the shell's integration script in
/// `GHOSTTY_SHELL_FEATURES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShellIntegrationFeatures {
    flags: [bool; 6],
}

impl ShellIntegrationFeatures {
    const NAMES: [&str; 6] = ["cursor", "sudo", "title", "ssh-env", "ssh-terminfo", "path"];

    pub(crate) fn parse(value: &str, current: Self) -> Option<Self> {
        let mut flags = current.flags;
        parse_flags(value, &Self::NAMES, &mut flags)?;
        Some(Self { flags })
    }

    /// The form the scripts read: each feature on, comma separated, with the
    /// cursor's blink as `cursor:blink` or `cursor:steady`.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "shell integration is a later slice")
    )]
    pub(crate) fn environment_value(self, cursor_blinks: bool) -> String {
        Self::NAMES
            .iter()
            .zip(self.flags)
            .filter(|(_, on)| *on)
            .map(|(name, _)| match *name {
                "cursor" if cursor_blinks => "cursor:blink".to_owned(),
                "cursor" => "cursor:steady".to_owned(),
                name => name.to_owned(),
            })
            .collect::<Vec<_>>()
            .join(",")
    }
}

impl Default for ShellIntegrationFeatures {
    fn default() -> Self {
        Self {
            flags: [true, false, true, false, false, true],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_name_the_cursor_title_and_path() {
        assert_eq!(
            ShellIntegrationFeatures::default().environment_value(true),
            "cursor:blink,title,path"
        );
    }

    #[test]
    fn a_feature_turned_off_is_left_out() {
        let features =
            ShellIntegrationFeatures::parse("no-cursor,sudo", ShellIntegrationFeatures::default())
                .unwrap();
        assert_eq!(features.environment_value(false), "sudo,title,path");
    }
}
