/// `adjust-cell-width` or `-height`: points, or a percentage, added to the
/// font's own cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum CellAdjustment {
    Points(f32),
    Percent(f32),
}

impl CellAdjustment {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        let number = |text: &str| text.trim().parse::<f32>().ok().filter(|n| n.is_finite());
        match value.strip_suffix('%') {
            Some(percent) => number(percent).map(Self::Percent),
            None => number(value).map(Self::Points),
        }
    }

    #[expect(dead_code, reason = "cell adjustment comes with font settings")]
    pub(crate) fn applied_to(self, size: f32) -> f32 {
        let adjusted = match self {
            Self::Points(points) => size + points,
            Self::Percent(percent) => size * (1.0 + percent / 100.0),
        };
        adjusted.max(1.0)
    }
}
