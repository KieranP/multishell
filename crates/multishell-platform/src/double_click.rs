//! How close two clicks are for the second to make a double one.

use std::time::Duration;

/// How long after a click another makes it a double one, which macOS lets the
/// user choose. Linux has no setting every desktop shares.
pub fn double_click_interval() -> Option<Duration> {
    #[cfg(target_os = "macos")]
    {
        Duration::try_from_secs_f64(objc2_app_kit::NSEvent::doubleClickInterval()).ok()
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_mac_says_how_fast_a_double_click_is() {
        let interval = double_click_interval();
        assert_eq!(interval.is_some(), cfg!(target_os = "macos"));
        assert_ne!(interval, Some(Duration::ZERO));
    }
}
