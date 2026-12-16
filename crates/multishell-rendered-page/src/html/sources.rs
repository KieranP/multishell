use super::tags::Tag;

/// Twice the widest an image is drawn, the page's column, so it stays sharp at two pixels a point.
const SHARP_COLUMN_WIDTH: u32 = 1960;

/// What the page can decode, so a source of another type gives way to the next.
const DRAWN_TYPES: [&str; 7] = [
    "image/bmp",
    "image/gif",
    "image/jpeg",
    "image/jpg",
    "image/png",
    "image/svg+xml",
    "image/webp",
];

/// A `<picture>` whose image has not come yet.
#[derive(Default)]
pub(super) struct OpenPicture<'html> {
    /// The first source's that applies.
    pub(super) candidates: Option<Vec<Candidate<'html>>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Candidate<'html> {
    address: &'html str,
    size: CandidateSize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum CandidateSize {
    /// Pixels to a point.
    Density(f64),
    /// Pixels across.
    Width(u32),
}

const NATURAL: CandidateSize = CandidateSize::Density(1.0);

impl<'html> OpenPicture<'html> {
    pub(super) fn offer(&mut self, source: &Tag<'html>, is_dark: bool) {
        let applies = source
            .value("media")
            .is_none_or(|media| matches_media(media, is_dark))
            && source.value("type").is_none_or(is_drawn_type);
        if self.candidates.is_none() && applies {
            let candidates = candidates(source.value("srcset").unwrap_or_default());
            self.candidates = (!candidates.is_empty()).then_some(candidates);
        }
    }
}

/// An image's own candidates, its `src` standing as the natural one where none is sized by width;
/// none where it has no `srcset`, so it is drawn as written.
pub(super) fn own_candidates<'html>(image: &Tag<'html>) -> Vec<Candidate<'html>> {
    let mut candidates = candidates(image.value("srcset").unwrap_or_default());
    let is_by_width = candidates
        .iter()
        .any(|candidate| matches!(candidate.size, CandidateSize::Width(_)));
    if let Some(address) = image.value("src")
        && !candidates.is_empty()
        && !is_by_width
    {
        candidates.push(Candidate {
            address,
            size: NATURAL,
        });
    }
    candidates
}

/// The sharpest where `is_sized`, as the tag then says how large it is drawn; else the one whose
/// own size is nearest the natural one, since nothing here scales a denser one down.
pub(super) fn best<'html>(candidates: &[Candidate<'html>], is_sized: bool) -> Option<&'html str> {
    let cost = |candidate: &Candidate<'_>| match candidate.size {
        CandidateSize::Density(density) if is_sized => -density,
        CandidateSize::Density(density) => (density - 1.0).abs(),
        CandidateSize::Width(width) if width >= SHARP_COLUMN_WIDTH => {
            f64::from(width - SHARP_COLUMN_WIDTH)
        }
        CandidateSize::Width(width) => f64::from(u32::MAX - width),
    };
    candidates
        .iter()
        .min_by(|a, b| cost(a).total_cmp(&cost(b)))
        .map(|candidate| candidate.address)
}

/// A `srcset`'s candidates by the HTML standard's rule: an address runs to a space, so it may
/// hold commas, and one ending in a comma has no descriptor.
fn candidates(srcset: &str) -> Vec<Candidate<'_>> {
    let mut candidates = Vec::new();
    let mut rest = srcset;
    loop {
        rest = rest.trim_start_matches(|character: char| {
            character.is_ascii_whitespace() || character == ','
        });
        if rest.is_empty() {
            return candidates;
        }
        let end = rest
            .find(|character: char| character.is_ascii_whitespace())
            .unwrap_or(rest.len());
        let (written, after) = rest.split_at(end);
        let address = written.trim_end_matches(',');
        let descriptor = if address.len() < written.len() {
            rest = after;
            ""
        } else {
            let (descriptor, next) = after.split_once(',').unwrap_or((after, ""));
            rest = next;
            descriptor.trim_ascii()
        };
        if let Some(size) = size(descriptor) {
            candidates.push(Candidate { address, size });
        }
    }
}

/// `None` for a descriptor that is neither `2x` nor `800w`, whose candidate is dropped.
fn size(descriptor: &str) -> Option<CandidateSize> {
    if descriptor.is_empty() {
        return Some(NATURAL);
    }
    if let Some(density) = descriptor.strip_suffix('x') {
        let density: f64 = density.parse().ok()?;
        return (density.is_finite() && density > 0.0).then_some(CandidateSize::Density(density));
    }
    let width = descriptor.split_ascii_whitespace().next()?;
    width
        .strip_suffix('w')?
        .parse()
        .ok()
        .map(CandidateSize::Width)
}

/// The theme's appearance and a screen are all that is known before layout, so a query on
/// anything else, the width say, does not match.
fn matches_media(media: &str, is_dark: bool) -> bool {
    let appearance = if is_dark { "dark" } else { "light" };
    media.split(',').any(|query| {
        query
            .to_ascii_lowercase()
            .split(" and ")
            .map(|condition| condition.split_ascii_whitespace().collect::<String>())
            .all(|condition| {
                matches!(condition.as_str(), "" | "all" | "screen" | "onlyscreen")
                    || condition == format!("(prefers-color-scheme:{appearance})")
            })
    })
}

fn is_drawn_type(mime_type: &str) -> bool {
    let essence = mime_type.split(';').next().unwrap_or_default().trim_ascii();
    DRAWN_TYPES
        .iter()
        .any(|drawn| drawn.eq_ignore_ascii_case(essence))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn density(address: &str, density: f64) -> Candidate<'_> {
        Candidate {
            address,
            size: CandidateSize::Density(density),
        }
    }

    fn width(address: &str, width: u32) -> Candidate<'_> {
        Candidate {
            address,
            size: CandidateSize::Width(width),
        }
    }

    #[test]
    fn a_srcsets_candidates_are_split_at_the_commas_between_them() {
        assert_eq!(
            candidates(" https://h/w_1,h_2/a.png 1.5x,b.png,\n c.png 2x "),
            [
                density("https://h/w_1,h_2/a.png", 1.5),
                density("b.png", 1.0),
                density("c.png", 2.0),
            ]
        );
    }

    #[test]
    fn a_candidate_with_a_descriptor_that_means_nothing_is_dropped() {
        assert_eq!(
            candidates("a.png 2y, b.png 0x, c.png nanx, d.png 80w 40h, e.png -3w"),
            [width("d.png", 80)]
        );
        assert_eq!(candidates(" , "), []);
    }

    #[test]
    fn an_image_is_drawn_at_its_natural_size_unless_the_tag_gives_one() {
        let candidates = [density("a", 1.0), density("b", 3.0), density("c", 2.0)];

        assert_eq!(best(&candidates, false), Some("a"));
        assert_eq!(best(&candidates, true), Some("b"));
        assert_eq!(best(&candidates[1..], false), Some("c"));
        assert_eq!(best(&[], true), None);
    }

    #[test]
    fn a_candidate_given_by_width_is_the_smallest_that_fills_the_column_sharply() {
        let candidates = [
            width("small", 640),
            width("huge", 6000),
            width("enough", 2000),
            width("medium", 1200),
        ];

        assert_eq!(best(&candidates, false), Some("enough"));
        assert_eq!(best(&[candidates[0], candidates[3]], false), Some("medium"));
    }

    #[test]
    fn a_media_query_matches_the_themes_appearance_and_a_screen_alone() {
        for media in [
            "",
            "all",
            "(prefers-color-scheme: dark)",
            "( PREFERS-COLOR-SCHEME:dark )",
            "only screen and (prefers-color-scheme: dark)",
            "print, (prefers-color-scheme: dark)",
        ] {
            assert!(matches_media(media, true), "{media}");
        }
        for media in [
            "print",
            "(prefers-color-scheme: light)",
            "not all",
            "(prefers-color-scheme: dark) and (min-width: 1px)",
        ] {
            assert!(!matches_media(media, true), "{media}");
        }
        assert!(matches_media("(prefers-color-scheme: light)", false));
    }
}
