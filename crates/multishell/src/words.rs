//! Every word the app shows, looked up by key at the call site through `t!`;
//! see Docs/design/translation.md.

#[cfg(test)]
mod audit;
mod catalogue;

use std::sync::LazyLock;

use catalogue::{Catalogue, Locale};

static APP: LazyLock<Catalogue> = LazyLock::new(|| {
    Catalogue::for_system(&[Locale {
        language: "en",
        source: include_str!("../locales/en/multishell.ftl"),
    }])
});

pub(crate) fn look_up(key: &str) -> String {
    APP.look_up(key, None)
}

/// `t!("tab-shell")`. A phrase that takes arguments gets its arm when the
/// first one is written.
macro_rules! t {
    ($key:literal) => {
        $crate::words::look_up($key)
    };
}
pub(crate) use t;

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::audit::{self, CallSite, Entries};
    use super::*;

    const SOURCE: &str = include_str!("../locales/en/multishell.ftl");

    fn sites() -> Vec<CallSite> {
        audit::call_sites(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"))
    }

    fn entries() -> Entries {
        audit::entries(SOURCE)
    }

    #[test]
    fn every_key_the_code_asks_for_is_in_the_catalogue() {
        let entries = entries();
        for site in sites() {
            assert!(
                entries.variables.contains_key(&site.key),
                "{} asks for {}, which the catalogue lacks",
                site.file.display(),
                site.key
            );
        }
    }

    #[test]
    fn the_catalogue_has_no_entry_nothing_asks_for() {
        let asked: Vec<String> = sites().into_iter().map(|it| it.key).collect();
        for key in entries().variables.keys() {
            assert!(
                asked.contains(key),
                "{key} is in the catalogue and nothing asks for it"
            );
        }
    }

    #[test]
    fn every_call_passes_the_arguments_its_phrase_takes() {
        let entries = entries();
        for site in sites() {
            let Some(takes) = entries.variables.get(&site.key) else {
                continue;
            };
            assert_eq!(
                &site.arguments,
                takes,
                "{} passes the wrong arguments to {}",
                site.file.display(),
                site.key
            );
        }
    }

    #[test]
    fn no_entry_is_blank_or_unparsable() {
        let entries = entries();
        assert!(
            entries.blank.is_empty(),
            "blank entries: {:?}",
            entries.blank
        );
        assert!(
            entries.unparsed.is_empty(),
            "unparsable: {:?}",
            entries.unparsed
        );
    }

    #[test]
    fn a_lookup_reads_the_embedded_catalogue() {
        assert_eq!(look_up("tab-shell"), "Shell");
    }
}
