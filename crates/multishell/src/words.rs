//! Every word the app shows, looked up by key at the call site through `t!`;
//! see docs/design/translation.md.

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

pub(crate) fn look_up_with(key: &str, arguments: &fluent_bundle::FluentArgs) -> String {
    APP.look_up(key, Some(arguments))
}

/// `t!("tab-shell")`, or `t!("count-worktrees", count = 3)` for a phrase
/// that takes arguments, each named as the phrase names it.
macro_rules! t {
    ($key:literal) => {
        $crate::words::look_up($key)
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {{
        let mut arguments = fluent_bundle::FluentArgs::new();
        $(arguments.set(stringify!($name), $value);)+
        $crate::words::look_up_with($key, &arguments)
    }};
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
    fn the_catalogue_parses_whole_with_no_entry_repeated() {
        let resource = fluent_bundle::FluentResource::try_new(SOURCE.to_owned()).unwrap();
        let language: unic_langid::LanguageIdentifier = "en".parse().unwrap();
        let mut bundle = fluent_bundle::FluentBundle::new(vec![language]);
        bundle.add_resource(resource).unwrap();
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
    fn no_view_labels_itself_with_a_literal() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for views in ["multishell/src", "multishell-ui/src"] {
            assert_eq!(audit::literal_labels(&crates.join(views)), []);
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

    #[test]
    fn a_phrase_taking_arguments_reads_them_by_name() {
        assert_eq!(
            t!("sidebar-counts", worktrees = 1, terminals = 8),
            "1 worktree · 8 terminals"
        );
    }
}
