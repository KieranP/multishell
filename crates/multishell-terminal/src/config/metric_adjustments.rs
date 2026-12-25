//! The `adjust-` keys: changes to what a font says of its cells and lines.

/// No font asks for more, and one typed by mistake stays cheap to draw.
const LARGEST_MEASUREMENT: i32 = 4096;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MetricAdjustment {
    /// Device pixels added.
    Pixels(i32),
    /// Added too, so -100 leaves nothing.
    Percent(f64),
}

impl MetricAdjustment {
    fn parse(value: &str) -> Option<Self> {
        match value.strip_suffix('%') {
            Some(percent) => {
                let percent = percent.parse::<f64>().ok()?;
                percent.is_finite().then_some(Self::Percent(percent))
            }
            None => value.parse().ok().map(Self::Pixels),
        }
    }

    fn applied_to(self, measurement: i32) -> i32 {
        match self {
            Self::Pixels(pixels) => measurement.saturating_add(pixels),
            Self::Percent(percent) => {
                let factor = (1.0 + percent / 100.0).max(0.0);
                (f64::from(measurement) * factor).round() as i32
            }
        }
    }
}

/// `length`, in device pixels not rounded, as the user has it and no less than
/// one.
pub(crate) fn adjusted_length(length: f64, adjustment: Option<MetricAdjustment>) -> f64 {
    let adjusted = match adjustment {
        None => return length,
        Some(MetricAdjustment::Pixels(pixels)) => length + f64::from(pixels),
        Some(MetricAdjustment::Percent(percent)) => length * (1.0 + percent / 100.0),
    };
    adjusted.clamp(1.0, f64::from(LARGEST_MEASUREMENT))
}

/// `measurement`, in device pixels, as the user has it and no less than
/// `least`.
pub(crate) fn adjusted(measurement: i32, adjustment: Option<MetricAdjustment>, least: i32) -> i32 {
    adjustment.map_or(measurement, |it| {
        it.applied_to(measurement).clamp(least, LARGEST_MEASUREMENT)
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MetricAdjustments {
    pub(crate) cell_width: Option<MetricAdjustment>,
    pub(crate) cell_height: Option<MetricAdjustment>,
    pub(crate) font_baseline: Option<MetricAdjustment>,
    pub(crate) underline_position: Option<MetricAdjustment>,
    pub(crate) underline_thickness: Option<MetricAdjustment>,
    pub(crate) strikethrough_position: Option<MetricAdjustment>,
    pub(crate) strikethrough_thickness: Option<MetricAdjustment>,
    pub(crate) overline_position: Option<MetricAdjustment>,
    pub(crate) overline_thickness: Option<MetricAdjustment>,
    pub(crate) box_thickness: Option<MetricAdjustment>,
    pub(crate) cursor_thickness: Option<MetricAdjustment>,
    pub(crate) cursor_height: Option<MetricAdjustment>,
    pub(crate) icon_height: Option<MetricAdjustment>,
}

impl MetricAdjustments {
    /// An empty value puts the key back to its default, as in Ghostty.
    pub(crate) fn apply(&mut self, key: &str, value: &str) -> Option<()> {
        let adjustment = match key {
            "adjust-cell-width" => &mut self.cell_width,
            "adjust-cell-height" => &mut self.cell_height,
            "adjust-font-baseline" => &mut self.font_baseline,
            "adjust-underline-position" => &mut self.underline_position,
            "adjust-underline-thickness" => &mut self.underline_thickness,
            "adjust-strikethrough-position" => &mut self.strikethrough_position,
            "adjust-strikethrough-thickness" => &mut self.strikethrough_thickness,
            "adjust-overline-position" => &mut self.overline_position,
            "adjust-overline-thickness" => &mut self.overline_thickness,
            "adjust-box-thickness" => &mut self.box_thickness,
            "adjust-cursor-thickness" => &mut self.cursor_thickness,
            "adjust-cursor-height" => &mut self.cursor_height,
            "adjust-icon-height" => &mut self.icon_height,
            _ => return None,
        };
        *adjustment = if value.is_empty() {
            None
        } else {
            Some(MetricAdjustment::parse(value)?)
        };
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell_height(values: &[&str]) -> Option<MetricAdjustment> {
        let mut read = MetricAdjustments::default();
        for value in values {
            let _ = read.apply("adjust-cell-height", value);
        }
        read.cell_height
    }

    #[test]
    fn an_adjustment_is_whole_pixels_or_a_percentage_and_anything_else_is_refused() {
        assert_eq!(cell_height(&["-3"]), Some(MetricAdjustment::Pixels(-3)));
        assert_eq!(
            cell_height(&["12.5%"]),
            Some(MetricAdjustment::Percent(12.5))
        );
        assert_eq!(cell_height(&["1.5"]), None);
        assert_eq!(cell_height(&["4", ""]), None);
    }

    #[test]
    fn an_adjusted_measurement_is_rounded_and_kept_within_its_bounds() {
        let percent = |percent| Some(MetricAdjustment::Percent(percent));
        assert_eq!(adjusted(34, None, 1), 34);
        assert_eq!(adjusted(34, percent(20.0), 1), 41);
        assert_eq!(adjusted(34, percent(-150.0), 1), 1);
        assert_eq!(adjusted(2, Some(MetricAdjustment::Pixels(-5)), 0), 0);
        assert_eq!(
            adjusted(34, Some(MetricAdjustment::Pixels(i32::MAX)), 1),
            LARGEST_MEASUREMENT
        );
    }
}
