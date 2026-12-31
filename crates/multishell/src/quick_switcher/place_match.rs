//! How well the typed text names a place's row: each word found in order through the title, or
//! starting a word of its location. See docs/design/quick-switcher/lists-and-matching.md.

use std::collections::BTreeSet;

use multishell_core::shared::text::folded;

use super::folding::FoldedCharacters;
use super::query::SwitcherQuery;
use super::rows::PATH_STEP;

const PER_LETTER: i32 = 10;
const AT_START: i32 = 60;
const AT_WORD_START: i32 = 50;
const FOLLOWING_ON: i32 = 40;
const GAP_OPENING: i32 = 15;
/// The most a gap before a letter costs, so one long name is not sunk.
const LARGEST_GAP_COST: i32 = 30;
/// A title match outweighs a location's, the title being what the row is.
const TITLE_WEIGHT: i32 = 2;
const LOCATION_PER_LETTER: i32 = 20;
const SEPARATORS: [char; 7] = ['-', '_', '/', '.', ':', '(', ')'];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PlaceMatch {
    pub(super) score: i32,
    /// The title's characters the text matched, which the row bolds.
    pub(super) title_offsets: BTreeSet<usize>,
}

/// One alignment of a word through a title: its score and the letters it took.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Alignment {
    score: i32,
    offsets: Vec<usize>,
}

impl PlaceMatch {
    /// `None` where some word is found neither in the title nor at the start
    /// of a word of the location.
    pub(super) fn new(query: &SwitcherQuery, title: &str, location: &str) -> Option<PlaceMatch> {
        let folded = FoldedCharacters::new(title);
        let mut location_words: Option<Vec<Vec<char>>> = None;
        let mut score = 0;
        let mut title_offsets = BTreeSet::new();
        for word in &query.words {
            let found = best_alignment(word, &folded.letters);
            let title_score = found.as_ref().map(|it| it.score * TITLE_WEIGHT);
            let location_score = word.len() as i32 * LOCATION_PER_LETTER;
            // Letters scattered through the title can score below the word
            // named outright where the row is, so the location is asked then.
            if title_score.unwrap_or(i32::MIN) < location_score {
                let words = location_words.get_or_insert_with(|| words_of(location));
                if words.iter().any(|it| it.starts_with(word)) {
                    score += location_score;
                    continue;
                }
            }
            let (found, title_score) = found.zip(title_score)?;
            score += title_score;
            let source_offset = |it: &usize| folded.source_offsets.get(*it);
            title_offsets.extend(found.offsets.iter().filter_map(source_offset));
        }
        Some(PlaceMatch {
            score,
            title_offsets,
        })
    }
}

/// Split where a word starts, and also whole between spaces, so `api` and
/// `billing-api` both find `billing-api`.
fn words_of(location: &str) -> Vec<Vec<char>> {
    let mut words = Vec::new();
    let mut current = Vec::new();
    let mut spaced = Vec::new();
    for letter in folded(location).chars() {
        if letter.is_whitespace() || letter == PATH_STEP {
            words.push(std::mem::take(&mut current));
            words.push(std::mem::take(&mut spaced));
        } else if SEPARATORS.contains(&letter) {
            words.push(std::mem::take(&mut current));
            spaced.push(letter);
        } else {
            current.push(letter);
            spaced.push(letter);
        }
    }
    words.push(current);
    words.push(spaced);
    words.retain(|word| !word.is_empty());
    words
}

/// The best of the greedy alignments from each place the first letter is, as
/// a path names its project first. Runs score as fzf's do.
fn best_alignment(word: &[char], title: &[char]) -> Option<Alignment> {
    let first = word.first()?;
    let mut best: Option<Alignment> = None;
    for (start, _) in title.iter().enumerate().filter(|(_, it)| *it == first) {
        let Some(found) =
            aligned(true, word, title, start).or_else(|| aligned(false, word, title, start))
        else {
            break;
        };
        if best.as_ref().is_none_or(|best| found.score > best.score) {
            best = Some(found);
        }
    }
    best
}

/// Greedy from `start`, a following letter first, then a word's start where
/// `prefers_word_starts`; plain greedy where that strands the rest.
fn aligned(
    prefers_word_starts: bool,
    word: &[char],
    title: &[char],
    start: usize,
) -> Option<Alignment> {
    let mut offsets = Vec::new();
    let mut score = 0;
    let mut from = start;
    let mut last: Option<usize> = None;
    let mut run_bonus = 0;
    for &letter in word {
        let preferred = match last {
            None => Some(start),
            Some(last) if title.get(last + 1) == Some(&letter) => Some(last + 1),
            Some(_) if prefers_word_starts => (from..title.len())
                .find(|&offset| title.get(offset) == Some(&letter) && starts_word(offset, title)),
            Some(_) => None,
        };
        let next = || (from..title.len()).find(|&offset| title.get(offset) == Some(&letter));
        let found = preferred.or_else(next)?;
        if last.is_some_and(|last| found == last + 1) {
            run_bonus = run_bonus.max(FOLLOWING_ON);
        } else {
            run_bonus = if found == 0 {
                AT_START
            } else if starts_word(found, title) {
                AT_WORD_START
            } else {
                0
            };
            if last.is_some() {
                score -= LARGEST_GAP_COST.min(GAP_OPENING + (found - from) as i32);
            }
        }
        score += PER_LETTER + run_bonus;
        offsets.push(found);
        last = Some(found);
        from = found + 1;
    }
    Some(Alignment { score, offsets })
}

fn starts_word(offset: usize, title: &[char]) -> bool {
    offset == 0
        || title
            .get(offset - 1)
            .is_some_and(|before| SEPARATORS.contains(before) || before.is_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matched(text: &str, title: &str, location: &str) -> Option<PlaceMatch> {
        PlaceMatch::new(&SwitcherQuery::new(text), title, location)
    }

    fn offsets(found: &PlaceMatch) -> Vec<usize> {
        found.title_offsets.iter().copied().collect()
    }

    #[test]
    fn letters_in_order_through_the_title_match_and_are_the_ones_bolded() {
        let found = matched("pbr", "Port block reuse", "").unwrap();
        assert_eq!(offsets(&found), [0, 5, 11]);
    }

    #[test]
    fn a_word_named_outright_later_in_the_path_beats_its_letters_scattered_before_it() {
        let found = matched("main", "multishell › main", "").unwrap();
        assert_eq!(offsets(&found), [13, 14, 15, 16]);
    }

    #[test]
    fn a_bracket_starts_a_word_as_a_space_does() {
        let bracketed = matched("port", "fix (Port fix)", "").unwrap();
        let spaced = matched("port", "fix  Port fix", "").unwrap();
        assert_eq!(bracketed.score, spaced.score);
    }

    #[test]
    fn letters_out_of_order_do_not_match() {
        assert!(matched("rbp", "Port block reuse", "").is_none());
    }

    #[test]
    fn a_letter_folding_to_two_matches_the_two_and_bolds_itself() {
        let found = matched("strasse", "Straße", "").unwrap();
        assert_eq!(offsets(&found), [0, 1, 2, 3, 4, 5]);
        assert!(matched("ß", "Strasse", "").is_some());
    }

    #[test]
    fn case_and_accents_are_ignored() {
        assert!(matched("CAFE", "café menu", "").is_some());
    }

    #[test]
    fn a_word_start_scores_above_the_same_letters_mid_word() {
        let at_start = matched("re", "retry backoff", "").unwrap();
        let mid_word = matched("re", "store", "").unwrap();
        assert!(at_start.score > mid_word.score);
    }

    #[test]
    fn letters_following_on_score_above_letters_spread_out() {
        let together = matched("port", "fix-port-block", "").unwrap();
        let spread = matched("port", "pricing-order-test", "").unwrap();
        assert!(together.score > spread.score);
    }

    #[test]
    fn a_word_matches_the_start_of_a_word_of_the_location_with_nothing_bolded() {
        let found = matched(
            "billing",
            "Retry backoff",
            "Claude · billing-api › Webhook retries",
        )
        .unwrap();
        assert!(found.title_offsets.is_empty());
    }

    #[test]
    fn a_location_is_matched_by_word_starts_not_letters_scattered_through_it() {
        assert!(matched("port", "Retry backoff", "billing-api › webhook-retries").is_none());
    }

    #[test]
    fn a_hyphenated_location_name_matches_whole() {
        assert!(matched("billing-api", "main", "billing-api").is_some());
    }

    #[test]
    fn every_word_must_match_somewhere() {
        assert!(matched("retry billing", "Retry backoff", "billing-api").is_some());
        assert!(matched("retry site", "Retry backoff", "billing-api").is_none());
    }

    #[test]
    fn a_word_named_outright_in_the_location_scores_above_letters_scattered_through_the_title() {
        let scattered = matched("api", "xaxpxi", "").unwrap();
        let named = matched("api", "xaxpxi", "billing › api").unwrap();
        assert!(named.score > scattered.score);
    }

    #[test]
    fn a_title_match_outscores_the_same_word_in_the_location() {
        let in_title = matched("api", "api", "billing").unwrap();
        let in_location = matched("api", "main", "api").unwrap();
        assert!(in_title.score > in_location.score);
    }
}
