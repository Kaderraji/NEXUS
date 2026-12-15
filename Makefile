# NEXUS — development tasks.
#
# Two Rust targets live here:
#   * nexus/                     the Phase 1 application (library + binary)
#   * nexus/research/phase-0.5/  the disposable Phase 0.5 measurement harness
#
# `make check` is the full gate: both crates build with --locked, both test
# suites run, and every measurement script is syntax-checked.
#
# The Ubuntu toolchain packages rustfmt and clippy separately; they are often
# absent. `app-fmt`/`app-lint` run them when the cargo subcommands exist and say
# so when they do not, so a machine without the tools is not silently green:
# the skip is printed. Do not silently drop a check when adding one.

APP      := nexus
HARNESS  := nexus/research/phase-0.5/harness
TARGET   := $(abspath nexus/research/phase-0.5/target)
SCRIPTS  := nexus/research/phase-0.5/scripts
RELEASE  := nexus/packaging/release

.PHONY: check build test lint app-check app-build app-test app-fmt app-lint \
        harness-build harness-test prov-test

# Full check: everything CI would run.
check: build test lint prov-test

build: harness-build app-build

test: harness-test app-test

app-check:
	cd $(APP) && cargo check --locked --all-targets

app-build:
	cd $(APP) && cargo build --locked

app-test:
	cd $(APP) && cargo test --locked

app-fmt:
	@if command -v cargo-fmt >/dev/null 2>&1; then \
		cd $(APP) && cargo fmt --check && echo "fmt: OK"; \
	else echo "fmt: SKIPPED (rustfmt is not installed)"; fi

app-lint:
	@if command -v cargo-clippy >/dev/null 2>&1; then \
		cd $(APP) && cargo clippy --locked --all-targets --all-features -- -D warnings \
			&& echo "clippy: OK"; \
	else echo "clippy: SKIPPED (clippy is not installed)"; fi

harness-build:
	cd $(HARNESS) && CARGO_TARGET_DIR=$(TARGET) cargo build --release --locked

harness-test:
	cd $(HARNESS) && CARGO_TARGET_DIR=$(TARGET) cargo test --release --locked

lint: app-fmt app-lint
	@for f in $(SCRIPTS)/*.py; do \
		python3 -c "import sys; compile(open(sys.argv[1], encoding='utf-8').read(), sys.argv[1], 'exec')" "$$f" || exit 1; \
	done
	@for f in $(SCRIPTS)/*.sh; do bash -n "$$f" || exit 1; done
	@python3 -c "import sys; compile(open(sys.argv[1], encoding='utf-8').read(), sys.argv[1], 'exec')" $(RELEASE)/nexus-release $(RELEASE)/nexus-provenance
	@for f in $(RELEASE)/*.sh nexus/packaging/*.sh; do bash -n "$$f" || exit 1; done
	@echo "lint: python and bash syntax OK"

# Release tooling: provenance writer/verifier, the release entry point, the
# packaging script and the signed-manifest verifier. The suites build only a
# toy crate in temporary repositories and use disposable test keys; no project
# artifact, production key or network is used.
prov-test:
	bash $(RELEASE)/test-nexus-provenance.sh
	bash $(RELEASE)/test-build-release.sh
	bash nexus/packaging/test-build-deb.sh
	bash $(RELEASE)/test-nexus-release.sh
