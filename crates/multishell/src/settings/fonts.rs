//! The families a font pop-up lists: those that suit it, then the rest below a
//! line, some programming fonts not being marked fixed-pitch.

use std::collections::HashSet;

use gpui::{App, Global};

use crate::words::t;

/// A pop-up's entry and the family it saves, `None` for the system's.
pub(super) type FontOption = (String, Option<String>);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct InstalledFonts {
    monospaced: Vec<String>,
    others: Vec<String>,
}

impl Global for InstalledFonts {}

impl InstalledFonts {
    /// Sorted for reading, the system's hidden faces left out.
    fn new(families: Vec<String>, is_monospaced: impl Fn(&str) -> bool) -> InstalledFonts {
        let mut families: Vec<String> = families.into_iter().filter(|it| !is_hidden(it)).collect();
        families.sort_by_key(|it| it.to_lowercase());
        families.dedup();
        let (monospaced, others) = families.into_iter().partition(|it| is_monospaced(it));
        InstalledFonts { monospaced, others }
    }

    fn has(&self, family: &str) -> bool {
        self.monospaced
            .iter()
            .chain(&self.others)
            .any(|it| it == family)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SuitedFamilies {
    Monospaced,
    Proportional,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct FontOptions {
    pub(super) suited: Vec<FontOption>,
    pub(super) others: Vec<FontOption>,
}

/// A chosen family this machine lacks stays listed, marked, and nothing is
/// called missing while `installed` is still being found.
pub(super) fn font_options(
    system: String,
    chosen: Option<&str>,
    suited: SuitedFamilies,
    installed: Option<&InstalledFonts>,
) -> FontOptions {
    let named = |families: &[String]| -> Vec<FontOption> {
        families
            .iter()
            .map(|it| (it.clone(), Some(it.clone())))
            .collect()
    };
    let mut options = FontOptions {
        suited: vec![(system, None)],
        others: Vec::new(),
    };
    if let Some(fonts) = installed {
        let (first, rest) = match suited {
            SuitedFamilies::Monospaced => (&fonts.monospaced, &fonts.others),
            SuitedFamilies::Proportional => (&fonts.others, &fonts.monospaced),
        };
        options.suited.extend(named(first));
        options.others = named(rest);
    }
    if let Some(family) = chosen.filter(|family| !installed.is_some_and(|it| it.has(family))) {
        let label = match installed {
            Some(_) => t!("option-not-installed", name = family),
            None => family.to_owned(),
        };
        options.suited.push((label, Some(family.to_owned())));
    }
    options
}

pub(super) fn is_font_installed(family: &str, cx: &App) -> bool {
    let families = cx.text_system().all_font_names();
    !is_hidden(family) && families.iter().any(|it| it == family)
}

/// The system's own faces, which no pop-up offers.
fn is_hidden(family: &str) -> bool {
    family.starts_with('.')
}

pub(super) fn known_fonts(cx: &App) -> Option<&InstalledFonts> {
    cx.try_global::<InstalledFonts>()
}

/// Off the main thread, as every font file installed is opened for its pitch.
pub(super) fn find_fonts(cx: &mut App) {
    let text_system = cx.text_system().clone();
    let finding = cx.background_executor().spawn(async move {
        let monospaced = monospaced_families();
        InstalledFonts::new(text_system.all_font_names(), |it| monospaced.contains(it))
    });
    cx.spawn(async move |cx| {
        let fonts = finding.await;
        cx.update(|cx| {
            cx.set_global(fonts);
            cx.refresh_windows();
        });
    })
    .detach();
}

/// The families whose font files say they are fixed-pitch, which GPUI does not tell.
fn monospaced_families() -> HashSet<String> {
    let mut database = fontdb::Database::new();
    database.load_system_fonts();
    database
        .faces()
        .filter(|face| face.monospaced)
        .flat_map(|face| face.families.iter().map(|(name, _)| name.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed() -> InstalledFonts {
        let families = ["menlo", "Arial", ".Hidden", "Fira Code", "Arial"];
        InstalledFonts::new(families.map(str::to_owned).to_vec(), |it| it != "Arial")
    }

    fn labels(options: &[FontOption]) -> Vec<&str> {
        options.iter().map(|it| it.0.as_str()).collect()
    }

    fn options(chosen: Option<&str>, suited: SuitedFamilies) -> FontOptions {
        font_options("System".to_owned(), chosen, suited, Some(&installed()))
    }

    #[test]
    fn a_code_fonts_list_starts_with_the_monospaced_families_and_the_interfaces_ends_with_them() {
        let code = options(None, SuitedFamilies::Monospaced);
        assert_eq!(labels(&code.suited), ["System", "Fira Code", "menlo"]);
        assert_eq!(labels(&code.others), ["Arial"]);

        let interface = options(None, SuitedFamilies::Proportional);
        assert_eq!(labels(&interface.suited), ["System", "Arial"]);
        assert_eq!(labels(&interface.others), ["Fira Code", "menlo"]);
    }

    #[test]
    fn a_chosen_family_this_machine_lacks_is_listed_as_not_installed() {
        let options = options(Some("Gone Mono"), SuitedFamilies::Monospaced);
        let missing = (
            t!("option-not-installed", name = "Gone Mono"),
            Some("Gone Mono".to_owned()),
        );
        assert_eq!(options.suited.last(), Some(&missing));
    }

    #[test]
    fn a_chosen_family_is_not_called_missing_before_the_fonts_are_found() {
        let options = font_options(
            "System".to_owned(),
            Some("Menlo"),
            SuitedFamilies::Monospaced,
            None,
        );
        assert_eq!(labels(&options.suited), ["System", "Menlo"]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_font_files_own_pitch_tells_menlo_from_helvetica() {
        let monospaced = monospaced_families();
        assert!(monospaced.contains("Menlo"));
        assert!(!monospaced.contains("Helvetica"));
    }
}
