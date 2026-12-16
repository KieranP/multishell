# Day-to-day entry points, the same on macOS and Linux; Docs/develop/rust-port.md.
# From a Mac, `Scripts/linux-run.sh make test` runs the suite on Linux too.

# Tests may write only the build tree, Cargo's caches and the temporary
# directories; Docs/develop/tests/conventions.md says why. macOS alone has a
# sandbox to enforce it.
SANDBOX_EXEC := $(shell command -v sandbox-exec 2>/dev/null)
ifneq ($(SANDBOX_EXEC),)
SANDBOX = $(SANDBOX_EXEC) -D REPO="$(CURDIR)" -D HOME="$(HOME)" -f Scripts/test-sandbox.sb
endif

# Where this file is, whatever folder make was started in. Through the shell, as
# make's own functions cut a path at its spaces.
ROOT := $(shell cd "$$(dirname "$$(echo '$(MAKEFILE_LIST)' | sed 's/^ //')")" && pwd)

SYSTEM := $(shell uname -s)
ifeq ($(SYSTEM),Darwin)
INSTALL_DIR ?= /Applications
INSTALLED_INTO = $(INSTALL_DIR)
else
PREFIX ?= $(HOME)/.local
INSTALLED_INTO = $(PREFIX)
endif

.PHONY: build run app release helpers install signing-identity clean test lint format

build:
	cargo build --workspace

# The app hands its shells the helper Cargo builds beside it.
run:
	cargo build -p multishell-cli
	cargo run -p multishell --bin Multishell

# The app under target/bundle/debug, with an id, state files and socket of its
# own worktree's.
app:
	"$(ROOT)/Scripts/make-app.sh" debug

release:
	"$(ROOT)/Scripts/make-app.sh" release

# `multishell` for every system a remote host may run, which a release also takes
# as far as the Rust targets installed allow.
helpers:
	"$(ROOT)/Scripts/make-helpers.sh"

install:
	"$(ROOT)/Scripts/make-app.sh" release "$(INSTALLED_INTO)"

# Once per Mac: the certificate that keeps the app's privacy permissions across
# builds; Docs/design/signing.md.
signing-identity:
	"$(ROOT)/Scripts/make-signing-identity.sh"

# Not by --target-dir: cargo then wants its tag there, which it leaves only in a
# folder it made itself, and make-app.sh's lock may have made this one.
clean:
	env -u CARGO_TARGET_DIR cargo clean --manifest-path "$(ROOT)/Cargo.toml"

# TESTS="name other_name" runs only the tests whose names contain one of them.
test:
	cargo test --workspace --no-run
	Scripts/without-login-shell.sh $(SANDBOX) cargo test --workspace --offline --no-fail-fast -- $(TESTS)

lint:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings

format:
	cargo fmt --all
