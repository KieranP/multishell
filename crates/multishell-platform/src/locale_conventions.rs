//! How each locale writes a number and counts its hours, which Linux offers no safe call for.
//! The tables are macOS 27.3's own answers. See docs/develop/macos-and-linux.md.

/// The thousands separator, then the decimal mark.
pub(crate) type Separators = (&'static str, &'static str);

const COMMA_AND_POINT: Separators = (",", ".");
const POINT_AND_COMMA: Separators = (".", ",");
const SPACE_AND_COMMA: Separators = ("\u{A0}", ",");
const SPACE_AND_POINT: Separators = ("\u{A0}", ".");
const NARROW_SPACE_AND_COMMA: Separators = ("\u{202F}", ",");
const APOSTROPHE_AND_COMMA: Separators = ("'", ",");
const APOSTROPHE_AND_POINT: Separators = ("'", ".");
const ARABIC: Separators = ("\u{66C}", "\u{66B}");
const ARABIC_AND_POINT: Separators = ("\u{66C}", ".");
const ARABIC_COMMA_AND_POINT: Separators = ("\u{60C}", ".");

/// By language. One not listed writes a comma, then a point.
const LANGUAGES: [(Separators, &str); 9] = [
    (
        POINT_AND_COMMA,
        "\
         ast az bs ca da de dsb el es eu fo fur fy gl hr hsb ia id is it jgo jv kgp kkj kl ku lb \
         lij ln lo lu mgh mk mua nds nl nnh pms pt rn ro rw sc scn seh sg sl sr su tr vi vmw wo \
         yrl",
    ),
    (
        SPACE_AND_COMMA,
        "\
         af agq bas be bg blo br bua cs cv dua dyo et ewo ff fi hu hy ie ka kab kea kk ksf ksh ky \
         lt lv nb nmg nn no nr oc os pl prg ru sah se shi sk smn sq ss sv szl tg tk tok ts tt tzm \
         uk uz ve yav zgh",
    ),
    (NARROW_SPACE_AND_COMMA, "eo fr rm vec"),
    (APOSTROPHE_AND_COMMA, "lmo wae"),
    (APOSTROPHE_AND_POINT, "gsw tn wal"),
    (SPACE_AND_POINT, "ba dje ht khq mfe ses twq tyv xh"),
    (ARABIC, "ckb fa ks lrc mzn ps"),
    (ARABIC_AND_POINT, "sd"),
    (ARABIC_COMMA_AND_POINT, "nqo"),
];

/// The regions that write a language another way than `LANGUAGES` says.
const REGIONS: [(&str, Separators, &str); 26] = [
    ("ar", POINT_AND_COMMA, "DZ LY MA TN"),
    (
        "ar",
        ARABIC,
        "BH DJ EG ER IL IQ JO KM KW LB MR OM PS QA SA SD SO SS SY TD YE",
    ),
    ("ber", POINT_AND_COMMA, "MA"),
    ("de", SPACE_AND_COMMA, "AT"),
    ("de", APOSTROPHE_AND_POINT, "CH LI"),
    (
        "en",
        POINT_AND_COMMA,
        "AR AT BE BR CL CO DE DK ES GR ID IT NL PL RO SI TR",
    ),
    (
        "en",
        SPACE_AND_COMMA,
        "AL BG CV CZ EE FI HU LT LV NO PT RU SE SK UA ZA",
    ),
    ("en", NARROW_SPACE_AND_COMMA, "FR GE"),
    ("en", APOSTROPHE_AND_POINT, "CH"),
    ("es", NARROW_SPACE_AND_COMMA, "HT"),
    (
        "es",
        COMMA_AND_POINT,
        "\
         419 AG BB BM BR BS BZ CA CU DM DO GD GT GY HN KN KY LC MX NI PA PE PR SV TC TT US VC VG \
         VI",
    ),
    ("ff", NARROW_SPACE_AND_COMMA, "BF"),
    ("ff", COMMA_AND_POINT, "GH GM LR NE NG SL"),
    ("fr", POINT_AND_COMMA, "LU MA"),
    ("fr", SPACE_AND_COMMA, "CA"),
    ("fr", APOSTROPHE_AND_POINT, "CH"),
    ("it", APOSTROPHE_AND_POINT, "CH"),
    ("kk", COMMA_AND_POINT, "CN"),
    ("ku", COMMA_AND_POINT, "IQ"),
    ("ms", POINT_AND_COMMA, "BN ID"),
    ("pa", ARABIC, "PK"),
    ("pt", SPACE_AND_COMMA, "AO CH CV FR GQ GW LU MO MZ PT ST TL"),
    ("qu", POINT_AND_COMMA, "BO"),
    ("sd", COMMA_AND_POINT, "IN"),
    ("sw", POINT_AND_COMMA, "CD"),
    ("uz", ARABIC, "AF"),
];

/// Where the clock counts twelve hours, whatever the language but for `TWENTY_FOUR_HOURS_IN`.
const TWELVE_HOUR_REGIONS: &str = "\
    419 AE AG AL AR AS AU BB BD BH BM BN BO BS BT CA CL CO CR CU CY DJ DM DO DZ EC EG EH ER ET FJ \
    FM GD GH GM GR GT GU GY HK HN IN IQ JM JO KH KI KN KP KR KW KY LB LC LR LS LY MH MO MP MR MW \
    MX MY NA NI NZ OM PA PE PG PH PK PR PS PW PY QA SA SB SD SG SL SO SS SV SY SZ TC TD TN TO TT \
    TW UM US UY VC VE VG VI VU WS YE ZM";
const TWENTY_FOUR_HOURS_IN: [(&str, &str); 3] = [("fr", "CA"), ("ku", "SY"), ("mus", "US")];
/// The languages that count twelve in a locale naming no region.
const TWELVE_HOUR_LANGUAGES: &str = "\
    ak am apw ar arn as bem bgc bho bn brx byn ccp ceb cho chr cic ckb csw doi dz ee el en fil \
    gaa gn gu haw hi iu kab km kn ko kok kpe ks kxv lkt mai mi mic mid ml mni moh mr ms naq nnp \
    nus nv ny om or osa pa pqm qu raj sa sat sd sm so sq syr ta te ti tig to trv ur vai wal xnr \
    yue";

/// What the user set for numbers, which may be another locale than their language's.
#[cfg(not(target_os = "macos"))]
pub(crate) fn locale_of_numbers() -> String {
    locale_set_for("LC_NUMERIC", |name| std::env::var(name).ok())
}

/// As `locale_of_numbers`, for the clock.
#[cfg(not(target_os = "macos"))]
pub(crate) fn locale_of_times() -> String {
    locale_set_for("LC_TIME", |name| std::env::var(name).ok())
}

/// In the order POSIX gives; a variable set to nothing counts as not set.
fn locale_set_for(category: &str, variable: impl Fn(&str) -> Option<String>) -> String {
    ["LC_ALL", category, "LANG"]
        .into_iter()
        .filter_map(variable)
        .find(|locale| !locale.is_empty())
        .unwrap_or_default()
}

pub(crate) fn separators_of(locale: &str) -> Separators {
    let (language, region) = language_and_region(locale);
    let by_region = REGIONS
        .iter()
        .find(|(of, _, regions)| *of == language && region.is_some_and(|it| lists(regions, it)))
        .map(|(_, separators, _)| *separators);
    let by_language = || {
        LANGUAGES
            .iter()
            .find(|(_, languages)| lists(languages, language))
    };
    by_region
        .or_else(|| by_language().map(|(separators, _)| *separators))
        .unwrap_or(COMMA_AND_POINT)
}

pub(crate) fn counts_twelve_hours(locale: &str) -> bool {
    match language_and_region(locale) {
        (language, None) => lists(TWELVE_HOUR_LANGUAGES, language),
        (language, Some(region)) => {
            lists(TWELVE_HOUR_REGIONS, region)
                && !TWENTY_FOUR_HOURS_IN.contains(&(language, region))
        }
    }
}

/// From `zh_TW.UTF-8`, `sr_RS@latin` or `zh-Hant-TW`, whose script of four letters is passed over.
fn language_and_region(locale: &str) -> (&str, Option<&str>) {
    let tag = locale.split(['.', '@']).next().unwrap_or_default();
    let mut parts = tag.split(['-', '_']);
    let language = parts.next().unwrap_or_default();
    (language, parts.find(|part| part.len() != 4))
}

fn lists(words: &str, word: &str) -> bool {
    words.split(' ').any(|it| it == word)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_times_follow_their_own_variable_before_the_language_and_after_lc_all() {
        let set_for = |category, variables: &[(&str, &str)]| {
            locale_set_for(category, |name| {
                let set = variables.iter().find(|(it, _)| *it == name);
                set.map(|(_, locale)| (*locale).to_owned())
            })
        };
        let apart = [("LANG", "en_US.UTF-8"), ("LC_TIME", "de_DE.UTF-8")];
        let over_all = [("LC_TIME", "de_DE.UTF-8"), ("LC_ALL", "sv_SE.UTF-8")];
        let emptied = [("LANG", "en_US.UTF-8"), ("LC_ALL", ""), ("LC_TIME", "")];

        assert_eq!(set_for("LC_TIME", &apart), "de_DE.UTF-8");
        assert_eq!(set_for("LC_NUMERIC", &apart), "en_US.UTF-8");
        assert_eq!(set_for("LC_TIME", &over_all), "sv_SE.UTF-8");
        assert_eq!(set_for("LC_TIME", &emptied), "en_US.UTF-8");
        assert_eq!(set_for("LC_TIME", &[]), "");
    }

    #[test]
    fn a_language_writes_its_own_thousands_and_fraction_and_english_a_comma_and_a_point() {
        assert_eq!(separators_of("en-GB"), (",", "."));
        assert_eq!(separators_of("de_DE.UTF-8"), (".", ","));
        assert_eq!(separators_of("ro_RO.UTF-8"), (".", ","));
        assert_eq!(separators_of("sv-SE"), ("\u{A0}", ","));
        assert_eq!(separators_of("fr-FR"), ("\u{202F}", ","));
        assert_eq!(separators_of("de_CH.UTF-8"), ("'", "."));
    }

    #[test]
    fn a_region_that_writes_its_language_another_way_wins_over_the_language() {
        assert_eq!(separators_of("es_ES.UTF-8"), POINT_AND_COMMA);
        assert_eq!(separators_of("es_MX.UTF-8"), COMMA_AND_POINT);
        assert_eq!(separators_of("de_AT.UTF-8"), SPACE_AND_COMMA);
        assert_eq!(separators_of("de_LI.UTF-8"), APOSTROPHE_AND_POINT);
        assert_eq!(separators_of("en_ZA.UTF-8"), SPACE_AND_COMMA);
        assert_eq!(separators_of("ar_EG.UTF-8"), ARABIC);
    }

    #[test]
    fn a_locale_no_table_names_writes_as_english_does_and_counts_twenty_four_hours() {
        for locale in ["", "C", "C.UTF-8", "POSIX", "xx_XX"] {
            assert_eq!(separators_of(locale), COMMA_AND_POINT, "{locale:?}");
            assert!(!counts_twelve_hours(locale), "{locale:?}");
        }
    }

    #[test]
    fn hours_go_by_the_region_and_by_the_language_where_none_is_named() {
        assert!(counts_twelve_hours("es_MX.UTF-8"));
        assert!(!counts_twelve_hours("es_ES.UTF-8"));
        assert!(!counts_twelve_hours("en_DE.UTF-8"));
        assert!(counts_twelve_hours("en_CA.UTF-8"));
        assert!(!counts_twelve_hours("fr_CA.UTF-8"));
        assert!(counts_twelve_hours("ko"));
        assert!(!counts_twelve_hours("eo"));
    }

    #[test]
    fn a_script_or_modifier_in_a_locale_does_not_hide_its_region() {
        for locale in ["zh_TW.UTF-8", "zh-Hant-TW", "sr_RS@latin", "sr-Latn-RS"] {
            let is_taiwan = locale.contains("TW");
            assert_eq!(counts_twelve_hours(locale), is_taiwan, "{locale}");
        }
        assert_eq!(separators_of("sr_RS.UTF-8@latin"), POINT_AND_COMMA);
    }
}
