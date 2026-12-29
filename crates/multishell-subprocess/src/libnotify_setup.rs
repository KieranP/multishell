//! The first setup of macOS's libnotify, finished before this process forks: a fork while another
//! thread is in it kills the child before its exec. See docs/develop/starting-programs.md.

use std::sync::Once;

use objc2_core_foundation::CFTimeZone;

pub(crate) fn finish_libnotify_setup() {
    static FINISHED: Once = Once::new();
    FINISHED.call_once(|| {
        // Reading the time zone has CoreFoundation ask libnotify to tell it of a change of zone.
        let _time_zone = CFTimeZone::system();
    });
}
