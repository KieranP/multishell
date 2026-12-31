//! The wait of a reply for what its request changed to show, so what is asked for next says it too.

use std::time::Duration;

use gpui::AsyncApp;

const CHECK_INTERVAL: Duration = Duration::from_millis(10);

/// Past `longest` it ends all the same, and the reply says what there is.
pub(super) async fn wait_while(
    longest: Duration,
    mut is_unsettled: impl FnMut(&mut AsyncApp) -> bool,
    cx: &mut AsyncApp,
) {
    let mut waited = Duration::ZERO;
    while waited < longest && is_unsettled(cx) {
        cx.background_executor().timer(CHECK_INTERVAL).await;
        waited += CHECK_INTERVAL;
    }
}
