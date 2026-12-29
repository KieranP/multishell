//! The system's words for what it refused, as the person at the app reads them.

use std::io;

/// Without the `(os error 13)` std adds, to go inside a sentence.
pub fn system_words(error: &io::Error) -> String {
    let text = error.to_string();
    match error.raw_os_error() {
        Some(errno) => text
            .strip_suffix(&format!(" (os error {errno})"))
            .unwrap_or(&text)
            .to_owned(),
        None => text,
    }
}

/// `system_words` where only the number was kept.
pub fn system_reason(errno: i32) -> String {
    system_words(&io::Error::from_raw_os_error(errno))
}

/// Where they stand by themselves.
pub fn system_sentence(error: &io::Error) -> String {
    let words = system_words(error);
    match error.raw_os_error() {
        Some(_) => format!("{words}."),
        None => words,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_of_the_systems_loses_its_number_and_a_programs_own_words_are_kept() {
        let denied = io::Error::from_raw_os_error(13);
        let own = io::Error::other("ssh said (os error 13)");

        assert_eq!(system_words(&denied), "Permission denied");
        assert_eq!(system_reason(13), "Permission denied");
        assert_eq!(system_sentence(&denied), "Permission denied.");
        assert_eq!(system_words(&own), "ssh said (os error 13)");
        assert_eq!(system_sentence(&own), "ssh said (os error 13)");
    }
}
