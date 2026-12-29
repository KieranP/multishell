//! Where a chart's points fall: each band's top as a share of the height, and
//! each slot's place across the width.

/// Where each band tops out, bottom to top, the last the whole.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ChartPoint {
    pub(super) tops: Vec<f64>,
}

/// An edge a band is drawn between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChartEdge {
    Baseline,
    TopOfBand(usize),
}

impl ChartPoint {
    pub(super) fn total(&self) -> f64 {
        self.tops.last().copied().unwrap_or_default()
    }

    pub(super) fn share_at(&self, edge: ChartEdge) -> f64 {
        match edge {
            ChartEdge::Baseline => 0.0,
            ChartEdge::TopOfBand(index) => self
                .tops
                .get(index)
                .copied()
                .unwrap_or_else(|| self.total()),
        }
    }
}

/// Points one after another with a reading in each, placed in slots from the
/// chart's left edge, so an area is never drawn across slots with none.
pub(super) fn placed_segments(points: &[Option<ChartPoint>]) -> Vec<Vec<(f64, &ChartPoint)>> {
    let mut segments: Vec<Vec<(f64, &ChartPoint)>> = Vec::new();
    let mut is_open = false;
    for (index, point) in points.iter().enumerate() {
        match (point, segments.last_mut()) {
            (None, _) => is_open = false,
            (Some(point), Some(segment)) if is_open => segment.push((index as f64 + 0.5, point)),
            (Some(point), _) => {
                segments.push(vec![(index as f64 + 0.5, point)]);
                is_open = true;
            }
        }
    }
    for segment in &mut segments {
        // A line through one point draws nothing, so a lone one spans its slot.
        if let [(middle, point)] = segment[..] {
            *segment = vec![(middle - 0.5, point), (middle + 0.5, point)];
        }
    }
    segments
}

/// The slot under a pointer `x` across a chart, `None` past either end.
pub(super) fn slot_at(x: f32, chart_width: f32, slot_count: usize) -> Option<usize> {
    if chart_width <= 0.0 || x < 0.0 || x > chart_width {
        return None;
    }
    let index = (x / chart_width * slot_count as f32).floor() as usize;
    Some(index.min(slot_count.checked_sub(1)?))
}

/// The middle of a slot across a chart, which `slot_at` turns back into it.
pub(super) fn slot_middle(index: usize, chart_width: f32, slot_count: usize) -> f32 {
    (index as f32 + 0.5) * chart_width / slot_count.max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point() -> Option<ChartPoint> {
        Some(ChartPoint {
            tops: vec![0.2, 0.3, 0.5],
        })
    }

    fn places(points: &[Option<ChartPoint>]) -> Vec<Vec<f64>> {
        placed_segments(points)
            .into_iter()
            .map(|segment| segment.into_iter().map(|(place, _)| place).collect())
            .collect()
    }

    #[test]
    fn points_are_split_where_a_slot_has_none_each_at_the_middle_of_its_own() {
        let drawn = places(&[None, point(), point(), None, None, point(), point()]);
        assert_eq!(drawn, [vec![1.5, 2.5], vec![5.5, 6.5]]);
        assert!(places(&[None, None]).is_empty());
    }

    #[test]
    fn a_lone_point_spans_its_whole_slot_so_it_has_width_to_draw() {
        assert_eq!(places(&[None, point(), None]), [vec![1.0, 2.0]]);
    }

    #[test]
    fn a_band_runs_from_the_one_under_it_to_its_own_top() {
        let point = point().unwrap();
        assert_eq!(point.share_at(ChartEdge::Baseline), 0.0);
        assert_eq!(point.share_at(ChartEdge::TopOfBand(1)), 0.3);
        assert_eq!(point.share_at(ChartEdge::TopOfBand(9)), point.total());
    }

    #[test]
    fn each_slots_middle_is_the_place_that_names_it_again() {
        for index in 0..60 {
            let x = slot_middle(index, 300.0, 60);
            assert_eq!(slot_at(x, 300.0, 60), Some(index));
        }
    }

    #[test]
    fn a_pointer_past_either_end_of_the_chart_is_over_no_slot() {
        assert_eq!(slot_at(-1.0, 600.0, 60), None);
        assert_eq!(slot_at(0.0, 600.0, 60), Some(0));
        assert_eq!(slot_at(300.0, 600.0, 60), Some(30));
        assert_eq!(slot_at(600.0, 600.0, 60), Some(59));
        assert_eq!(slot_at(601.0, 600.0, 60), None);
        assert_eq!(slot_at(0.0, 0.0, 60), None);
    }
}
