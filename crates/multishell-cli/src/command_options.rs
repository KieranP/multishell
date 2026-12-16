//! `--name value` pairs and bare `--flag`s after the subcommand. Anything else
//! is a usage error, so a typo in a hook line is caught rather than ignored.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::usage_error::UsageError;

const SECONDS_IN_A_DAY: f64 = 86_400.0;

pub(crate) struct CommandOptions {
    values: HashMap<String, String>,
    present_flags: HashSet<String>,
    topic: &'static str,
}

impl CommandOptions {
    pub(crate) fn parse(
        arguments: &[String],
        valued: &[&str],
        flags: &[&str],
        topic: &'static str,
    ) -> Result<CommandOptions, UsageError> {
        let mut values = HashMap::new();
        let mut present_flags = HashSet::new();
        let mut rest = arguments.iter();
        while let Some(argument) = rest.next() {
            let unexpected = || UsageError::new(format!("unexpected argument {argument}"), topic);
            let Some(name) = argument.strip_prefix("--") else {
                return Err(unexpected());
            };
            if flags.contains(&name) {
                present_flags.insert(name.to_owned());
                continue;
            }
            if !valued.contains(&name) {
                return Err(unexpected());
            }
            let value = rest.next().ok_or_else(unexpected)?;
            values.insert(name.to_owned(), value.clone());
        }
        Ok(CommandOptions {
            values,
            present_flags,
            topic,
        })
    }

    pub(crate) fn has(&self, flag: &str) -> bool {
        self.present_flags.contains(flag)
    }

    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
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
        count.map(Some).ok_or_else(|| {
            UsageError::new(format!("--{name} takes a count above zero"), self.topic)
        })
    }

    /// Whole or fractional seconds up to a day.
    pub(crate) fn seconds(&self, name: &str) -> Result<Option<Duration>, UsageError> {
        let Some(seconds) = self.double(name)? else {
            return Ok(None);
        };
        if seconds > 0.0 && seconds <= SECONDS_IN_A_DAY {
            return Ok(Some(Duration::from_secs_f64(seconds)));
        }
        Err(UsageError::new(
            format!("--{name} takes seconds above zero, a day at most"),
            self.topic,
        ))
    }

    /// `true` alone, so a report leaves the field out rather than sending the default.
    pub(crate) fn only_if_true(&self, name: &str) -> Option<bool> {
        (self.get(name) == Some("true")).then_some(true)
    }

    /// `false` alone, for a field whose absence means true.
    pub(crate) fn only_if_false(&self, name: &str) -> Option<bool> {
        (self.get(name) == Some("false")).then_some(false)
    }

    fn number<Number: std::str::FromStr>(&self, name: &str) -> Result<Option<Number>, UsageError> {
        let Some(value) = self.get(name) else {
            return Ok(None);
        };
        value.parse().map(Some).map_err(|_| {
            UsageError::new(format!("--{name} takes a number, not {value}"), self.topic)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &[&str]) -> Vec<String> {
        line.iter().map(|word| (*word).to_owned()).collect()
    }

    fn parsed(line: &[&str]) -> Result<CommandOptions, UsageError> {
        CommandOptions::parse(&words(line), &["pid", "exit"], &["force"], "state")
    }

    #[test]
    fn valued_options_and_flags_are_read_in_any_order() {
        let options = parsed(&["--force", "--pid", "42", "--exit", "1"]).unwrap();
        assert!(options.has("force"));
        assert_eq!(options.int32("pid"), Ok(Some(42)));
        assert_eq!(options.get("exit"), Some("1"));
        assert_eq!(options.int32("missing"), Ok(None));
    }

    #[test]
    fn a_word_without_dashes_an_unknown_name_or_a_missing_value_is_unexpected() {
        for line in [&["stray"][..], &["--pdi", "4"], &["--pid"]] {
            let error = parsed(line).err().unwrap();
            assert!(
                error.message.starts_with("unexpected argument "),
                "{line:?}"
            );
            assert_eq!(error.topic, Some("state"));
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
    fn only_true_itself_reads_as_true() {
        let options = CommandOptions::parse(
            &words(&["--shell", "yes"]),
            &["shell", "resumes"],
            &[],
            "state",
        )
        .unwrap();
        assert_eq!(options.only_if_true("shell"), None);
        let options =
            CommandOptions::parse(&words(&["--shell", "true"]), &["shell"], &[], "state").unwrap();
        assert_eq!(options.only_if_true("shell"), Some(true));
    }

    #[test]
    fn only_false_itself_reads_as_false() {
        let read = |value: &str| {
            CommandOptions::parse(&words(&["--wakes", value]), &["wakes"], &[], "state")
                .unwrap()
                .only_if_false("wakes")
        };
        assert_eq!(read("false"), Some(false));
        assert_eq!(read("true"), None);
        assert_eq!(read("no"), None);
    }
}
