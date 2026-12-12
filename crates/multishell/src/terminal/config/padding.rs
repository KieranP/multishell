/// `window-padding-x` or `-y`: the space before and after the grid, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Padding {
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
        let number = |text: &str| {
            text.trim()
                .parse::<f32>()
                .ok()
                .filter(|points| points.is_finite() && *points >= 0.0)
        };
        match value.split_once(',') {
            Some((start, end)) => Some(Self {
                start: number(start)?,
                end: number(end)?,
            }),
            None => number(value).map(Self::even),
        }
    }
}
