//! `--name value` or `--name=value` pairs and bare `--flag`s after the subcommand.
//! Anything else is a usage error, so a typo in a hook line is caught, not ignored.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use uuid::Uuid;

use crate::arguments::tab_or_pane_id;
use crate::outcome::UsageError;

const SECONDS_IN_A_DAY: f64 = 86_400.0;

#[derive(Debug)]
pub(crate) struct CommandOptions {
    values: HashMap<&'static str, String>,
    present_flags: HashSet<&'static str>,
    declared_valued: Vec<&'static str>,
    declared_flags: Vec<&'static str>,
}

impl CommandOptions {
    /// An option given twice keeps its last value.
    pub(crate) fn parse(
        arguments: &[String],
        valued: &[&'static str],
        flags: &[&'static str],
    ) -> Result<CommandOptions, UsageError> {
        let mut values = HashMap::new();
        let mut present_flags = HashSet::new();
        let mut rest = arguments.iter();
        while let Some(argument) = rest.next() {
            let unexpected = || UsageError::new(format!("unexpected argument {argument}"));
            let typed = argument.strip_prefix("--").ok_or_else(unexpected)?;
            if let Some(flag) = flags.iter().find(|flag| **flag == typed) {
                present_flags.insert(*flag);
                continue;
            }
            let (name, joined) = match typed.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (typed, None),
            };
            let name = valued
                .iter()
                .find(|valued| **valued == name)
                .ok_or_else(unexpected)?;
            let value = match joined {
                Some(value) => value.to_owned(),
                None => rest.next().ok_or_else(unexpected)?.clone(),
            };
            values.insert(*name, value);
        }
        Ok(CommandOptions {
            values,
            present_flags,
            declared_valued: valued.to_vec(),
            declared_flags: flags.to_vec(),
        })
    }

    pub(crate) fn has(&self, flag: &str) -> bool {
        debug_assert!(
            self.declared_flags.contains(&flag),
            "--{flag} is read but no flag of the command's"
        );
        self.present_flags.contains(flag)
    }

    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        debug_assert!(
            self.declared_valued.contains(&name),
            "--{name} is read but no option of the command's"
        );
        self.values.get(name).map(String::as_str)
    }

    pub(crate) fn tab_or_pane_id(&self, name: &str) -> Result<Option<Uuid>, UsageError> {
        self.get(name).map(tab_or_pane_id).transpose()
    }

    /// `None` where the option is not given; a value that is no number is a usage error.
    pub(crate) fn int32(&self, name: &str) -> Result<Option<i32>, UsageError> {
        self.number(name)
    }

    pub(crate) fn double(&self, name: &str) -> Result<Option<f64>, UsageError> {
        self.number(name)
    }

    pub(crate) fn count(&self, name: &str) -> Result<Option<usize>, UsageError> {
        let Some(count) = self.number::<i64>(name)? else {
            return Ok(None);
        };
        let count = usize::try_from(count).ok().filter(|count| *count > 0);
        count
            .map(Some)
            .ok_or_else(|| UsageError::new(format!("--{name} takes a count above zero")))
    }

    /// Whole or fractional seconds up to a day.
    pub(crate) fn seconds(&self, name: &str) -> Result<Option<Duration>, UsageError> {
        let Some(seconds) = self.double(name)? else {
            return Ok(None);
        };
        if seconds > 0.0 && seconds <= SECONDS_IN_A_DAY {
            return Ok(Some(Duration::from_secs_f64(seconds)));
        }
        Err(UsageError::new(format!(
            "--{name} takes seconds above zero, a day at most"
        )))
    }

    /// `true` alone, any other value being as if unsaid.
    pub(crate) fn is_true(&self, name: &str) -> bool {
        self.get(name) == Some("true")
    }

    /// `false` alone, for what is true unless said.
    pub(crate) fn is_false(&self, name: &str) -> bool {
        self.get(name) == Some("false")
    }

    fn number<Number: std::str::FromStr>(&self, name: &str) -> Result<Option<Number>, UsageError> {
        let Some(value) = self.get(name) else {
            return Ok(None);
        };
        value
            .parse()
            .map(Some)
            .map_err(|_| UsageError::new(format!("--{name} takes a number, not {value}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::words;

    fn parsed(line: &[&str]) -> Result<CommandOptions, UsageError> {
        CommandOptions::parse(&words(line), &["pid", "exit"], &["force"])
    }

    #[test]
    fn valued_options_and_flags_are_read_in_any_order() {
        let options = parsed(&["--force", "--pid", "42", "--exit", "1"]).unwrap();
        assert!(options.has("force"));
        assert_eq!(options.int32("pid"), Ok(Some(42)));
        assert_eq!(options.get("exit"), Some("1"));
    }

    #[test]
    fn a_word_without_dashes_an_unknown_name_or_a_missing_value_is_unexpected() {
        for line in [&["stray"][..], &["--pdi", "4"], &["--pid"]] {
            let error = parsed(line).err().unwrap();
            assert!(
                error.message.starts_with("unexpected argument "),
                "{line:?}"
            );
        }
    }

    #[test]
    fn a_value_may_be_joined_to_its_option_by_an_equals_sign_the_first_of_any() {
        let options = parsed(&["--pid=42", "--force", "--exit=a=b"]).unwrap();
        assert_eq!(options.int32("pid"), Ok(Some(42)));
        assert!(options.has("force"));
        assert_eq!(options.get("exit"), Some("a=b"));
    }

    #[test]
    fn a_value_joined_or_apart_may_be_empty_and_takes_no_word_after_it() {
        for line in [&["--exit="][..], &["--exit", ""]] {
            assert_eq!(parsed(line).unwrap().get("exit"), Some(""), "{line:?}");
        }
        assert_eq!(
            parsed(&["--exit=", "1"]).err().unwrap().message,
            "unexpected argument 1"
        );
    }

    #[test]
    fn the_last_of_an_option_given_twice_counts_however_each_is_spelt() {
        let exit = |line: &[&str]| parsed(line).unwrap().get("exit").map(str::to_owned);
        assert_eq!(exit(&["--exit", "1", "--exit=2"]).as_deref(), Some("2"));
        assert_eq!(exit(&["--exit=1", "--exit", "2"]).as_deref(), Some("2"));
    }

    #[test]
    fn a_flag_given_a_value_or_an_unknown_name_with_one_is_unexpected_as_typed() {
        for argument in ["--force=true", "--force=", "--pdi=4", "--=4"] {
            assert_eq!(
                parsed(&[argument]).err().unwrap().message,
                format!("unexpected argument {argument}")
            );
        }
    }

    #[test]
    fn a_value_that_is_no_number_is_a_usage_error_naming_it() {
        let options = parsed(&["--pid", "x"]).unwrap();
        assert_eq!(
            options.int32("pid").err().unwrap().message,
            "--pid takes a number, not x"
        );
    }

    #[test]
    fn a_count_is_above_zero_and_seconds_go_up_to_a_day() {
        let options = |value: &str| parsed(&["--pid", value]).unwrap();
        assert_eq!(options("20").count("pid"), Ok(Some(20)));
        assert_eq!(options("20").count("exit"), Ok(None));
        assert!(options("0").count("pid").is_err());
        assert!(options("-1").count("pid").is_err());
        assert_eq!(
            options("0.5").seconds("pid"),
            Ok(Some(Duration::from_millis(500)))
        );
        for value in ["0", "-1", "86401", "inf", "NaN"] {
            assert!(options(value).seconds("pid").is_err(), "{value}");
        }
    }

    #[test]
    #[should_panic(expected = "--fore is read but no flag of the command's")]
    fn reading_a_flag_the_command_never_declared_is_caught_and_not_read_as_absent() {
        parsed(&[]).unwrap().has("fore");
    }

    #[test]
    #[should_panic(expected = "--pdi is read but no option of the command's")]
    fn reading_an_option_the_command_never_declared_is_caught_and_not_read_as_absent() {
        let _never_read = parsed(&[]).unwrap().get("pdi");
    }

    #[test]
    fn only_true_itself_reads_as_true() {
        let read = |value: &str| {
            CommandOptions::parse(&words(&["--shell", value]), &["shell"], &[])
                .unwrap()
                .is_true("shell")
        };
        assert!(read("true"));
        assert!(!read("yes"));
    }

    #[test]
    fn only_false_itself_reads_as_false() {
        let read = |value: &str| {
            CommandOptions::parse(&words(&["--wakes", value]), &["wakes"], &[])
                .unwrap()
                .is_false("wakes")
        };
        assert!(read("false"));
        assert!(!read("true") && !read("no"));
    }
}
