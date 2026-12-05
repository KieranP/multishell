# Day-to-day entry points. Each is a thin wrapper; the real work is in
# SwiftPM and Scripts/, which CI calls too.

CONFIG ?= debug
APP     = build/Multishell.app
INSTALL_DIR ?= /Applications

# Queues a second worktree's suites behind the first, whose wall-clock bounds
# it would break. Why, and why -k: Docs/develop/build/building-locally.md.
TEST_LOCK_FILE ?= $(HOME)/Library/Caches/multishell-test.lock
LOCKF := $(shell command -v lockf 2>/dev/null)
ifneq ($(LOCKF),)
LOCK = $(LOCKF) -k "$(TEST_LOCK_FILE)"
endif

# Tests may write only the build tree, SwiftPM's caches and the temporary directories. Why
# --disable-sandbox, and where it runs unconfined: Docs/develop/build/building-locally.md.
SANDBOX_EXEC := $(shell command -v sandbox-exec 2>/dev/null)
ifneq ($(SANDBOX_EXEC),)
SWIFT_TEST = Scripts/without-login-shell.sh $(SANDBOX_EXEC) -D REPO="$(CURDIR)" -D HOME="$(HOME)" -f Scripts/test-sandbox.sb swift test --skip-build --disable-sandbox
else
SWIFT_TEST = Scripts/without-login-shell.sh swift test --skip-build
endif

.PHONY: libghostty grammars build release test test-timings theme-audit compile-app lint format require-prettier install run clean signing-identity

## Once per machine: the certificate that keeps the app's privacy permissions.
signing-identity:
	Scripts/make-signing-identity.sh

## Build libghostty from the submodule; a no-op while nothing it reads changed.
libghostty:
	Scripts/build-ghostty.sh

## Download the tree-sitter grammars at their pins; a no-op once they are there.
grammars:
	Scripts/fetch-grammars.sh

## Build the app bundle (debug). `make build CONFIG=release` for optimised.
build: libghostty grammars
	Scripts/make-app.sh $(CONFIG)

## Build an optimised bundle.
release: libghostty grammars
	Scripts/make-app.sh release

## Test everything but the theme audit. Built before the lock and run under it; why in
## Docs/develop/build/building-locally.md.
test: libghostty grammars
	swift build --build-tests
	$(LOCK) Scripts/one-test-per-core.sh $(SWIFT_TEST)

## Time every test suite into Tests/suite-timings.tsv, which CI splits its test
## runners by. Serial, so a test's time is its own; continuous-integration.md.
test-timings: libghostty grammars
	swift build --build-tests
	rm -rf .build/test-timings
	mkdir -p .build/test-timings
	$(LOCK) $(SWIFT_TEST) --no-parallel --xunit-output .build/test-timings/results.xml
	Scripts/suite-timings.sh .build/test-timings/*.xml > .build/test-timings/suite-timings.tsv
	mv .build/test-timings/suite-timings.tsv Tests/suite-timings.tsv

## Draw the window in an all-white and an all-black theme and fail on any part the
## theme does not reach. Left out of `test`; why in Docs/design/appearance/themes.md.
theme-audit: libghostty grammars
	swift build --build-tests
	MULTISHELL_THEME_AUDIT=1 $(LOCK) $(SWIFT_TEST) --filter MonochromeThemeTests

## Compile the macOS app without bundling; catches SwiftUI errors fast.
compile-app: libghostty grammars
	swift build --target MultishellAppUI

## Build release and copy into /Applications (or INSTALL_DIR=...).
install: libghostty grammars
	Scripts/make-app.sh release "$(INSTALL_DIR)"

## Report style and correctness violations. Same commands CI runs; fails on
## any finding.
lint:
	swift format lint --strict --recursive --parallel Sources Tests Package.swift
	swiftlint lint --quiet

## Rewrite files in place to the project style (.swift-format, .prettierrc).
format: require-prettier
	swift format --in-place --recursive --parallel Sources Tests Package.swift
	prettier --write --log-level warn '**/*.md'

## Markdown goes through prettier, which the toolchain does not ship and CI
## does not run.
require-prettier:
	@command -v prettier >/dev/null || { echo "prettier not found: brew install prettier"; exit 1; }

## Build and launch the debug bundle.
run: build
	open "$(APP)"

clean:
	rm -rf build .build
