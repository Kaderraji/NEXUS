# NEXUS — development tasks.
#
# This repo currently contains no NEXUS application code, only the Phase 0 /
# 0.5 research record and the disposable measurement harness. `make check` is
# therefore: build the harness, run its (empty) test target, and verify that
# every measurement script still parses.
#
# rustfmt and clippy are NOT installed in the Ubuntu-provided toolchain, so
# formatting/linting of Rust code cannot be part of the check. Do not silently
# drop a check when adding one — add the tool explicitly, or say it is missing.

HARNESS := nexus/research/phase-0.5/harness
TARGET  := $(abspath nexus/research/phase-0.5/target)
SCRIPTS := nexus/research/phase-0.5/scripts

.PHONY: check build test lint

# Full check: everything CI would run.
check: build test lint

build:
	cd $(HARNESS) && CARGO_TARGET_DIR=$(TARGET) cargo build --release --locked

test:
	cd $(HARNESS) && CARGO_TARGET_DIR=$(TARGET) cargo test --release --locked

lint:
	@for f in $(SCRIPTS)/*.py; do \
		python3 -c "import sys; compile(open(sys.argv[1], encoding='utf-8').read(), sys.argv[1], 'exec')" "$$f" || exit 1; \
	done
	@for f in $(SCRIPTS)/*.sh; do bash -n "$$f" || exit 1; done
	@echo "lint: python and bash syntax OK (no rustfmt/clippy in this toolchain)"
