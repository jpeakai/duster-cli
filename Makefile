# Central command point. Run everything from the project root.

VERSION := v$(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

# The pinned toolchain lives in rust-toolchain.toml; it is also the minimum
# supported Rust version. Override to try another: make check TOOLCHAIN=beta
TOOLCHAIN ?= $(shell sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
SYSROOT := $(shell rustup run $(TOOLCHAIN) rustc --print sysroot)
# Put the pinned toolchain first on PATH so cargo, rustc and clippy all come
# from it, even where another Rust (Homebrew, say) is installed.
export PATH := $(SYSROOT)/bin:$(PATH)
CARGO := cargo
HOST := $(shell rustup run $(TOOLCHAIN) rustc -vV | sed -n 's/^host: //p')
LLVM_BIN := $(SYSROOT)/lib/rustlib/$(HOST)/bin

INSTALL_DIR ?= $(HOME)/.work/bin
DIST := dist
STAGE := tmp/dist

# Line coverage the unit tests alone must reach, in percent.
COVERAGE_MIN := 80
COV_DIR := tmp/coverage

.DEFAULT_GOAL := help
.PHONY: help setup build lock test test-intel fmt fmt-check lint coverage audit bench check install dist version clean

help: ## List the documented targets.
	@awk 'BEGIN {FS = ":.*## "} /^[a-zA-Z0-9_-]+:.*## / {printf "%-12s %s\n", $$1, $$2}' $(MAKEFILE_LIST)

setup: ## Install the pinned toolchain with rustfmt, clippy, llvm-tools and both targets.
	rustup toolchain install $(TOOLCHAIN) --profile minimal \
		--component rustfmt --component clippy --component llvm-tools \
		--target aarch64-apple-darwin --target x86_64-apple-darwin

build: ## Build the optimised binary at target/release/duster.
	$(CARGO) build --release --locked

lock: ## Refresh Cargo.lock after changing Cargo.toml (every other target refuses to).
	$(CARGO) update --workspace


test: ## Run unit and end-to-end tests (fixtures land in tmp/test-fixtures).
	$(CARGO) test --locked

test-intel: ## Run the tests as x86_64 (an Intel Mac, or Apple Silicon with Rosetta).
	$(CARGO) test --locked --target x86_64-apple-darwin

fmt: ## Format the source.
	$(CARGO) fmt

fmt-check: ## Fail if the source is not formatted.
	$(CARGO) fmt --check

# Lint levels live in Cargo.toml [lints]: every lint is an error.
lint: ## Clippy (all + pedantic + cognitive complexity), every lint an error.
	$(CARGO) clippy --locked --all-targets

# Coverage uses rustc's own instrumentation and the llvm-tools component:
# no third-party cargo subcommand. Only the unit tests are measured: the
# end-to-end tests in tests/ run under `make test` and do not count here.
coverage: ## Fail unless unit tests cover at least COVERAGE_MIN percent of lines.
	rm -rf $(COV_DIR)
	mkdir -p $(COV_DIR)
	RUSTFLAGS="-C instrument-coverage" CARGO_TARGET_DIR=$(COV_DIR)/target \
		LLVM_PROFILE_FILE="$(CURDIR)/$(COV_DIR)/raw/%p-%m.profraw" \
		$(CARGO) test --locked --bins
	$(LLVM_BIN)/llvm-profdata merge -sparse $(COV_DIR)/raw/*.profraw -o $(COV_DIR)/duster.profdata
	@objects=$$(RUSTFLAGS="-C instrument-coverage" CARGO_TARGET_DIR=$(COV_DIR)/target $(CARGO) test --locked --bins --no-run --message-format=json 2>/dev/null \
		| jq -r 'select(.executable != null) | "--object " + .executable' | tr '\n' ' '); \
	$(LLVM_BIN)/llvm-cov report --instr-profile=$(COV_DIR)/duster.profdata $$objects \
		--ignore-filename-regex='/rustc/|/\.cargo/|/tests/|/benches/|/testutil\.rs' | tee $(COV_DIR)/report.txt
	@awk -v min=$(COVERAGE_MIN) '/^TOTAL/ { pct = $$(NF-3); sub("%", "", pct); \
		printf "line coverage: %s%% (minimum %s%%)\n", pct, min; found = 1; exit (pct + 0 < min) } \
		END { if (!found) { print "no TOTAL line in coverage report"; exit 1 } }' $(COV_DIR)/report.txt

# cargo-audit is cargo's `npm audit`: it checks Cargo.lock against the
# RustSec advisory database. It is a development tool, not a dependency of
# duster, and is installed inside the project so nothing global changes.
AUDIT := tmp/tools/bin/cargo-audit

$(AUDIT):
	$(CARGO) install cargo-audit --locked --root tmp/tools

audit: $(AUDIT) ## Check every dependency against the RustSec advisory database.
	$(AUDIT) audit --db tmp/advisory-db --deny warnings

bench: build ## Time scans of a generated tree (results are machine-specific).
	$(CARGO) bench --locked

check: fmt-check lint coverage test ## Everything CI runs: format, lint, unit coverage gate, all tests.

install: build ## Copy the binary into INSTALL_DIR (default ~/.work/bin).
	mkdir -p $(INSTALL_DIR)
	cp target/release/duster $(INSTALL_DIR)/duster

version: ## Print the version the next release tag must carry.
	@echo $(VERSION)

# DUSTER_RELEASE marks the binary as a release build; `duster update`
# refuses to overwrite anything else without --force.
dist: ## Build both macOS architectures into dist/ with checksums.txt.
	mkdir -p $(DIST)
	@for pair in aarch64-apple-darwin:arm64 x86_64-apple-darwin:amd64; do \
		target=$${pair%%:*}; arch=$${pair##*:}; \
		DUSTER_RELEASE=1 $(CARGO) build --release --locked --target $$target || exit 1; \
		mkdir -p $(STAGE)/$$arch || exit 1; \
		cp target/$$target/release/duster LICENSE README.md $(STAGE)/$$arch/ || exit 1; \
		tar -czf $(DIST)/duster_$(VERSION)_darwin_$$arch.tar.gz -C $(STAGE)/$$arch duster LICENSE README.md || exit 1; \
	done
	shasum -a 256 $(DIST)/*.tar.gz | sed 's#  $(DIST)/#  #' > $(DIST)/checksums.txt
	@cat $(DIST)/checksums.txt

clean: ## Remove build output and temporary files.
	$(CARGO) clean
	rm -rf $(DIST) tmp
