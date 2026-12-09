# NEXUS — development tasks.
#
# Two Rust targets live here:
#   * nexus/                     the Phase 1 application (library + binary)
#   * nexus/research/phase-0.5/  the disposable Phase 0.5 measurement harness
#
# `make check` is the full gate: both crates build with --locked, both test
# suites run, and every measurement script is syntax-checked.
#
# rustfmt and clippy are NOT installed in the Ubuntu-provided toolchain, so
# Rust formatting and linting cannot be part of the check. Do not silently drop
# a check when adding one — add the tool explicitly, or say it is missing.

APP      := nexus
HARNESS  := nexus/research/phase-0.5/harness
TARGET   := $(abspath nexus/research/phase-0.5/target)
SCRIPTS  := nexus/research/phase-0.5/scripts

.PHONY: check build test lint app-check app-build app-test harness-build harness-test

# Full check: everything CI would run.
check: build test lint

build: harness-build app-build

test: harness-test app-test

app-check:
	cd $(APP) && cargo check --locked --all-targets

app-build:
	cd $(APP) && cargo build --locked

app-test:
	cd $(APP) && cargo test --locked

harness-build:
	cd $(HARNESS) && CARGO_TARGET_DIR=$(TARGET) cargo build --release --locked

harness-test:
	cd $(HARNESS) && CARGO_TARGET_DIR=$(TARGET) cargo test --release --locked

lint:
	@for f in $(SCRIPTS)/*.py; do \
		python3 -c "import sys; compile(open(sys.argv[1], encoding='utf-8').read(), sys.argv[1], 'exec')" "$$f" || exit 1; \
	done
	@for f in $(SCRIPTS)/*.sh; do bash -n "$$f" || exit 1; done
	@echo "lint: python and bash syntax OK (no rustfmt/clippy in this toolchain)"
