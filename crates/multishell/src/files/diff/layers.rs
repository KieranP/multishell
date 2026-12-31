//! A row's text cut where the layers drawn over it begin and end: its syntax
//! colours, and the tints of a selection, find's matches and changed words.

use std::ops::Range;

/// A stretch of a row's text with one colour and one tint behind it.
#[derive(Debug, PartialEq)]
pub(crate) struct Piece<F, B> {
    pub(crate) range: Range<usize>,
    pub(crate) fore: Option<F>,
    pub(crate) back: Option<B>,
}

/// A row's text cut into pieces, the uppermost of `tints` first and hiding those under it.
/// Each layer's ranges are in text order and do not overlap.
pub(crate) fn layered<F: Copy, B: Copy, const LAYERS: usize>(
    fore: &[(Range<usize>, F)],
    tints: [&[(Range<usize>, B)]; LAYERS],
) -> Vec<Piece<F, B>> {
    let tinted = tints.iter().flat_map(|tint| tint.iter());
    // A cut inside a run would draw joined letters apart, and an empty range tints nothing.
    let mut cuts: Vec<usize> = fore
        .iter()
        .map(|(range, _)| range)
        .chain(tinted.map(|(range, _)| range))
        .filter(|range| !range.is_empty())
        .flat_map(|range| [range.start, range.end])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut fore = LayerCursor(fore);
    let mut tints = tints.map(LayerCursor);
    cuts.windows(2)
        .filter_map(|pair| {
            let (start, end) = (*pair.first()?, *pair.get(1)?);
            let piece = Piece {
                range: start..end,
                fore: fore.covering(start),
                back: tints.iter_mut().find_map(|tint| tint.covering(start)),
            };
            (piece.fore.is_some() || piece.back.is_some()).then_some(piece)
        })
        .collect()
}

/// What of a layer is still ahead, as the offsets asked for only grow.
struct LayerCursor<'a, T>(&'a [(Range<usize>, T)]);

impl<T: Copy> LayerCursor<'_, T> {
    fn covering(&mut self, offset: usize) -> Option<T> {
        while let Some(((range, value), ahead)) = self.0.split_first() {
            if range.end > offset {
                return range.contains(&offset).then_some(*value);
            }
            self.0 = ahead;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(range: Range<usize>, fore: Option<char>, back: Option<char>) -> Piece<char, char> {
        Piece { range, fore, back }
    }

    #[test]
    fn pieces_carry_each_layer_that_covers_them_the_upper_tint_winning_and_skip_bare_text() {
        let fore = [(0..4, 'k'), (6..8, 's')];
        let under = [(2..7, 'u')];
        let over = [(3..5, 'o')];

        let pieces = layered(&fore, [&over, &under]);

        assert_eq!(
            pieces,
            [
                piece(0..2, Some('k'), None),
                piece(2..3, Some('k'), Some('u')),
                piece(3..4, Some('k'), Some('o')),
                piece(4..5, None, Some('o')),
                piece(5..6, None, Some('u')),
                piece(6..7, Some('s'), Some('u')),
                piece(7..8, Some('s'), None),
            ]
        );
    }

    #[test]
    fn an_empty_selection_cuts_no_piece_in_two() {
        let pieces = layered::<char, char, 1>(&[(0..4, 'k')], [&[(2..2, 's')]]);

        assert_eq!(pieces, [piece(0..4, Some('k'), None)]);
    }

    #[test]
    fn a_long_rows_pieces_are_as_each_of_its_offsets_is_covered() {
        let layer = |step: usize, length: usize| -> Vec<(Range<usize>, usize)> {
            (0..200)
                .map(|at| (at * step..at * step + length, at))
                .collect()
        };
        let (fore, found, changed) = (layer(7, 5), layer(11, 3), layer(13, 13));
        let selection = [(40..90, 1000)];
        let covering = |layer: &[(Range<usize>, usize)], offset: usize| {
            let covers = layer.iter().find(|(range, _)| range.contains(&offset));
            covers.map(|(_, value)| *value)
        };

        let pieces = layered(&fore, [&selection, &found, &changed]);

        for offset in 0..3000 {
            let tints = [&selection[..], &found, &changed];
            let expected = (
                covering(&fore, offset),
                tints.iter().find_map(|tint| covering(tint, offset)),
            );
            let piece = pieces.iter().find(|piece| piece.range.contains(&offset));
            let drawn = piece.map_or((None, None), |piece| (piece.fore, piece.back));
            assert_eq!(drawn, expected, "{offset}");
        }
    }
}
