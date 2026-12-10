use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use unic_langid::LanguageIdentifier;

/// One locale's Fluent text, embedded in the binary.
pub(crate) struct Locale {
    pub(crate) language: &'static str,
    pub(crate) source: &'static str,
}

/// The words of one locale, chosen from those a module ships by the system's
/// preferred languages; there is no picker (design/translation.md).
pub(crate) struct Catalogue {
    bundle: FluentBundle<FluentResource>,
}

impl Catalogue {
    /// The first of `locales` is the fallback when the system asks for none we have.
    pub(crate) fn for_system(locales: &[Locale]) -> Catalogue {
        let requested: Vec<LanguageIdentifier> = sys_locale::get_locales()
            .filter_map(|tag| tag.parse().ok())
            .collect();
        Catalogue::for_languages(locales, &requested)
    }

    fn for_languages(locales: &[Locale], requested: &[LanguageIdentifier]) -> Catalogue {
        let available: Vec<LanguageIdentifier> = locales
            .iter()
            .map(|locale| language(locale.language))
            .collect();
        let fallback = &available[0];
        let chosen = fluent_langneg::negotiate_languages(
            requested,
            &available,
            Some(fallback),
            fluent_langneg::NegotiationStrategy::Lookup,
        )[0]
        .clone();
        let source = locales[available.iter().position(|it| *it == chosen).unwrap_or(0)].source;
        Catalogue::new(chosen, source)
    }

    /// An embedded catalogue that does not parse is a build defect, so it panics.
    fn new(language: LanguageIdentifier, source: &str) -> Catalogue {
        let resource = FluentResource::try_new(source.to_owned())
            .unwrap_or_else(|(_, errors)| panic!("the catalogue does not parse: {errors:?}"));
        let mut bundle = FluentBundle::new_concurrent(vec![language]);
        // Fluent wraps each argument in bidi isolation marks, which Swift's
        // catalogue never did and a terminal or a log prints as noise.
        bundle.set_use_isolating(false);
        bundle
            .add_resource(resource)
            .unwrap_or_else(|errors| panic!("the catalogue repeats an entry: {errors:?}"));
        Catalogue { bundle }
    }

    /// A key with no entry answers with itself, so a slip shows on screen
    /// rather than as a blank.
    pub(crate) fn look_up(&self, key: &str, arguments: Option<&FluentArgs>) -> String {
        let Some(pattern) = self.bundle.get_message(key).and_then(|it| it.value()) else {
            return key.to_owned();
        };
        let mut errors = Vec::new();
        self.bundle
            .format_pattern(pattern, arguments, &mut errors)
            .into_owned()
    }
}

fn language(tag: &str) -> LanguageIdentifier {
    tag.parse()
        .unwrap_or_else(|_| panic!("{tag} is not a language tag"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGLISH: &str = "
count-worktrees = { $count ->
    [one] { $count } worktree
   *[other] { $count } worktrees
}
greeting = Hello { $name } and { $other }
";
    const GERMAN: &str = "greeting = Hallo { $name } und { $other }\n";

    fn english() -> Catalogue {
        Catalogue::new(language("en"), ENGLISH)
    }

    fn counted(catalogue: &Catalogue, count: i64) -> String {
        let mut arguments = FluentArgs::new();
        arguments.set("count", count);
        catalogue.look_up("count-worktrees", Some(&arguments))
    }

    #[test]
    fn a_counted_phrase_reads_as_singular_and_plural() {
        let catalogue = english();
        assert_eq!(counted(&catalogue, 1), "1 worktree");
        assert_eq!(counted(&catalogue, 4), "4 worktrees");
    }

    #[test]
    fn a_count_carries_no_grouping_separator() {
        assert_eq!(counted(&english(), 12345), "12345 worktrees");
    }

    #[test]
    fn arguments_are_named_and_not_isolated() {
        let mut arguments = FluentArgs::new();
        arguments.set("name", "a");
        arguments.set("other", "b");
        assert_eq!(
            english().look_up("greeting", Some(&arguments)),
            "Hello a and b"
        );
    }

    #[test]
    fn a_key_with_no_entry_answers_with_itself() {
        assert_eq!(english().look_up("no-such-key", None), "no-such-key");
    }

    #[test]
    fn the_system_language_picks_its_catalogue_and_falls_back_to_the_first() {
        let locales = [
            Locale {
                language: "en",
                source: ENGLISH,
            },
            Locale {
                language: "de",
                source: GERMAN,
            },
        ];
        let mut arguments = FluentArgs::new();
        arguments.set("name", "a");
        arguments.set("other", "b");
        let german = Catalogue::for_languages(&locales, &[language("de-AT")]);
        assert_eq!(
            german.look_up("greeting", Some(&arguments)),
            "Hallo a und b"
        );
        let unknown = Catalogue::for_languages(&locales, &[language("ja")]);
        assert_eq!(
            unknown.look_up("greeting", Some(&arguments)),
            "Hello a and b"
        );
    }
}
