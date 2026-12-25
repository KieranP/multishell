use super::value::finite_number;

/// `window-padding-x` or `-y`: the space before and after the grid, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Padding {
    pub(crate) start: f32,
    pub(crate) end: f32,
}

impl Padding {
    pub(crate) const fn even(points: f32) -> Self {
        Self {
            start: points,
            end: points,
        }
    }

    /// One number for both sides, or two separated by a comma.
    pub(crate) fn parse(value: &str) -> Option<Self> {
        let number = |text: &str| finite_number(text.trim()).filter(|points| *points >= 0.0);
        match value.split_once(',') {
            Some((start, end)) => Some(Self {
                start: number(start)?,
                end: number(end)?,
            }),
            None => number(value).map(Self::even),
        }
    }
}
