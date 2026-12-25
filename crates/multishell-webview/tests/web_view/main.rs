//! The page in WebKit's own view, which is made on the main thread with no window shown.

#![allow(clippy::panic, clippy::unwrap_used)]

#[cfg(target_os = "macos")]
mod on_a_mac;

#[cfg(target_os = "macos")]
fn main() {
    on_a_mac::run(std::env::args().skip(1));
}

#[cfg(not(target_os = "macos"))]
fn main() {}
