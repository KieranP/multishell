pub(crate) fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// A Ghostty packed struct: names to turn on, `no-` names to turn off, and
/// `true` or `false` for all of them at once.
pub(crate) fn parse_flags(value: &str, names: &[&str], flags: &mut [bool]) -> Option<()> {
    for part in value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        match part {
            "true" | "false" => flags.fill(part == "true"),
            _ => {
                let (name, on) = part
                    .strip_prefix("no-")
                    .map_or((part, true), |name| (name, false));
                let index = names.iter().position(|candidate| *candidate == name)?;
                flags[index] = on;
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_turn_on_off_and_all_at_once() {
        let names = ["cursor", "sudo"];
        let mut flags = [true, false];
        parse_flags("no-cursor,sudo", &names, &mut flags).unwrap();
        assert_eq!(flags, [false, true]);
        parse_flags("false", &names, &mut flags).unwrap();
        assert_eq!(flags, [false, false]);
        assert_eq!(parse_flags("unknown", &names, &mut flags), None);
    }
}
