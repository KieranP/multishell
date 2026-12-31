# Day-to-day entry points, the same on macOS and Linux; docs/develop/build/building-locally.md.
# From a Mac, `scripts/linux-run.sh make test` runs the suite on Linux too.

# Holds the tests to what docs/develop/tests/conventions.md says they may write and
# connect to. Only macOS has one.
SANDBOX_EXEC := $(shell command -v sandbox-exec 2>/dev/null)
ifneq ($(SANDBOX_EXEC),)
SANDBOX = $(SANDBOX_EXEC) -D REPO="$(ROOT)" -D HOME="$(HOME)" -f "$(ROOT)/scripts/test-sandbox.sb"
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

.PHONY: build run app release helpers install signing-identity clean test theme-audit lint format

build:
	cargo build --workspace

# The app hands its shells the helper Cargo builds beside it.
run:
	cargo build -p multishell-cli
	cargo run -p multishell --bin Multishell

# The app under target/bundle/debug, with an id, state files and socket of its
# own worktree's.
app:
	"$(ROOT)/scripts/make-app.sh" debug

release:
	"$(ROOT)/scripts/make-app.sh" release

# `multishell` for every system a remote host may run, which a release also takes
# as far as the Rust targets installed allow.
helpers:
	"$(ROOT)/scripts/make-helpers.sh"

install:
	"$(ROOT)/scripts/make-app.sh" release "$(INSTALLED_INTO)"

# Once per Mac: the certificate that keeps the app's privacy permissions across
# builds; docs/design/signing.md.
signing-identity:
	"$(ROOT)/scripts/make-signing-identity.sh"

# Not by --target-dir: cargo then wants its tag there, which it leaves only in a
# folder it made itself, and make-app.sh's lock may have made this one.
clean:
	env -u CARGO_TARGET_DIR cargo clean --manifest-path "$(ROOT)/Cargo.toml"

# TESTS="name other_name" runs only the tests whose names contain one of them.
test:
	cargo test --manifest-path "$(ROOT)/Cargo.toml" --workspace --no-run
	"$(ROOT)/scripts/without-login-shell.sh" $(SANDBOX) "$(ROOT)/scripts/run-tests.py" $(TESTS)

# Draws the app in an all-white and an all-black theme and fails on any part the theme does
# not reach. On a Mac only. SHOTS=dir keeps the shots that failed.
theme-audit:
	"$(ROOT)/scripts/screenshots/theme-audit.sh" $(if $(SHOTS),"$(SHOTS)")

# CI's Linux image has shellcheck. A Mac without it leaves the scripts to CI.
SHELLCHECK := $(shell command -v shellcheck 2>/dev/null)

lint:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo clippy --workspace -- -D warnings
ifneq ($(SHELLCHECK),)
	"$(SHELLCHECK)" "$(ROOT)"/scripts/*.sh "$(ROOT)"/scripts/*/*.sh
else
	@echo "shellcheck is not installed: scripts/ was not checked"
endif

format:
	cargo fmt --all
