# Day-to-day entry points, the same on macOS and Linux; Docs/develop/rust-port.md.
# From a Mac, `Scripts/linux-run.sh make test` runs the suite on Linux too.

# Tests may write only the build tree, Cargo's caches and the temporary
# directories; Docs/develop/tests/conventions.md says why. macOS alone has a
# sandbox to enforce it.
SANDBOX_EXEC := $(shell command -v sandbox-exec 2>/dev/null)
ifneq ($(SANDBOX_EXEC),)
SANDBOX = $(SANDBOX_EXEC) -D REPO="$(CURDIR)" -D HOME="$(HOME)" -f Scripts/test-sandbox.sb
endif

.PHONY: build run test lint format

build:
	cargo build --workspace

# The app hands its shells the helper Cargo builds beside it.
run:
	cargo build -p multishell-cli
	cargo run -p multishell --bin Multishell

# TESTS="name other_name" runs only the tests whose names contain one of them.
test:
	cargo test --workspace --no-run
	Scripts/without-login-shell.sh $(SANDBOX) cargo test --workspace --offline -- $(TESTS)

lint:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings

format:
	cargo fmt --all
