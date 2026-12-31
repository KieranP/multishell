pub(super) fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "1" | "t" | "T" | "true" => Some(true),
        "0" | "f" | "F" | "false" => Some(false),
        _ => None,
    }
}

/// Written plainly or as `1_000`, `0x10`, `0o17` or `0b11`, as Ghostty takes it.
pub(super) fn whole_number<T: TryFrom<u64>>(value: &str) -> Option<T> {
    let unsigned = value.strip_prefix('+').unwrap_or(value);
    let (radix, digits) = match unsigned.split_at_checked(2) {
        Some(("0x" | "0X", digits)) => (16, digits),
        Some(("0o" | "0O", digits)) => (8, digits),
        Some(("0b" | "0B", digits)) => (2, digits),
        _ => (10, unsigned),
    };
    // `from_str_radix` takes a sign of its own.
    if digits.starts_with(['_', '+']) || digits.ends_with('_') {
        return None;
    }
    let number = u64::from_str_radix(&digits.replace('_', ""), radix).ok()?;
    T::try_from(number).ok()
}

pub(super) fn finite_number(value: &str) -> Option<f32> {
    let number = value.parse::<f32>().ok()?;
    number.is_finite().then_some(number)
}

/// Digits alone, as `from_str_radix` also takes a sign.
pub(super) fn hex_number(digits: &str) -> Option<u32> {
    let are_digits = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    are_digits.then(|| u32::from_str_radix(digits, 16).ok())?
}

/// A Ghostty packed struct: names to turn on, `no-` names to turn off, or one
/// bool for all. `flags` comes in as the key's defaults, where each line starts.
pub(super) fn parse_flags(value: &str, names: &[&str], flags: &mut [bool]) -> Option<()> {
    if let Some(all) = parse_bool(value) {
        flags.fill(all);
        return Some(());
    }
    for part in value.split(',').map(str::trim) {
        let (name, on) = part
            .strip_prefix("no-")
            .map_or((part, true), |name| (name, false));
        let mut named = names.iter().zip(flags.iter_mut());
        let (_, flag) = named.find(|(candidate, _)| **candidate == name)?;
        *flag = on;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_number_past_its_type_or_with_a_stray_sign_or_underscore_is_refused() {
        assert_eq!(whole_number::<u32>("+0xffff_ffff"), Some(u32::MAX));
        for refused in [
            "",
            "0x",
            "_1",
            "1_",
            "0x_1",
            "0x+1",
            "++1",
            "-1",
            "1.5",
            "12ab",
            "0b2",
            "4294967296",
        ] {
            assert_eq!(whole_number::<u32>(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_number_that_is_not_finite_and_hex_digits_with_a_sign_are_refused() {
        assert_eq!(finite_number("1.5"), Some(1.5));
        for refused in ["nan", "inf", "-infinity", "1e99", "", "1x"] {
            assert_eq!(finite_number(refused), None, "{refused}");
        }
        assert_eq!(hex_number("2502"), Some(0x2502));
        for refused in ["+41", "", "g", "100000000"] {
            assert_eq!(hex_number(refused), None, "{refused}");
        }
    }

    #[test]
    fn flags_turn_on_off_and_all_at_once() {
        let names = ["cursor", "sudo"];
        let mut flags = [true, false];
        parse_flags("no-cursor,sudo", &names, &mut flags).unwrap();
        assert_eq!(flags, [false, true]);
        parse_flags("false", &names, &mut flags).unwrap();
        assert_eq!(flags, [false, false]);
        for refused in ["unknown", "true,sudo", "cursor,"] {
            assert_eq!(parse_flags(refused, &names, &mut flags), None, "{refused}");
        }
    }
}
