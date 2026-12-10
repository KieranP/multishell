/// `mouse-scroll-multiplier`: rows per wheel notch, and per row of a
/// trackpad's precise scroll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollMultiplier {
    pub(crate) precision: f32,
    pub(crate) discrete: f32,
}

impl Default for ScrollMultiplier {
    fn default() -> Self {
        Self {
            precision: 1.0,
            discrete: 3.0,
        }
    }
}

impl ScrollMultiplier {
    const RANGE: std::ops::RangeInclusive<f32> = 0.01..=10_000.0;

    /// A bare number sets both; `precision:` and `discrete:` set one each.
    pub(crate) fn parse(value: &str, current: Self) -> Option<Self> {
        let clamp = |text: &str| {
            text.trim()
                .parse::<f32>()
                .ok()
                .filter(|number| number.is_finite())
                .map(|number| number.clamp(*Self::RANGE.start(), *Self::RANGE.end()))
        };
        if let Some(both) = clamp(value) {
            return Some(Self {
                precision: both,
                discrete: both,
            });
        }
        let mut result = current;
        for part in value.split(',') {
            let (name, number) = part.split_once(':')?;
            let number = clamp(number)?;
            match name.trim() {
                "precision" => result.precision = number,
                "discrete" => result.discrete = number,
                _ => return None,
            }
        }
        Some(result)
    }
}
