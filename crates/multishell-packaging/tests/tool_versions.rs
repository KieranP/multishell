//! `.tool-versions` beside what else names a version of the same tool.
#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a panic is how a test fails"
)]

use std::fs;
use std::path::Path;

fn read(file: &str) -> String {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(repository.join(file)).unwrap()
}

fn after<'a>(prefix: &str, text: &'a str) -> &'a str {
    text.lines()
        .find_map(|line| line.strip_prefix(prefix))
        .unwrap_or_else(|| panic!("no line starts with {prefix}"))
}

fn numbers(version: &str) -> Vec<u32> {
    version
        .trim_matches('"')
        .split('.')
        .map(|it| it.parse().unwrap())
        .collect()
}

#[test]
fn the_zig_a_developer_is_given_is_the_one_the_linux_image_and_ci_build_with() {
    assert_eq!(
        after("zig ", &read(".tool-versions")),
        after("ARG ZIG_VERSION=", &read("scripts/linux/Containerfile"))
    );
}

#[test]
fn the_rust_a_developer_is_given_is_no_older_than_the_oldest_that_builds() {
    let given = read(".tool-versions");
    let manifest = read("Cargo.toml");
    assert!(numbers(after("rust ", &given)) >= numbers(after("rust-version = ", &manifest)));
}
