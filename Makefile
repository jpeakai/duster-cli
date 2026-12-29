# Central command point. Run everything from the project root.

VERSION := v$(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
INSTALL_DIR ?= $(HOME)/.work/bin
DIST := dist
STAGE := tmp/dist

.DEFAULT_GOAL := help
.PHONY: help build test fmt fmt-check lint check install dist version clean

help: ## List the documented targets.
	@awk 'BEGIN {FS = ":.*## "} /^[a-zA-Z0-9_-]+:.*## / {printf "%-10s %s\n", $$1, $$2}' $(MAKEFILE_LIST)

build: ## Build the optimised binary at target/release/duster.
	cargo build --release --locked

test: ## Run unit and end-to-end tests (fixtures land in tmp/test-fixtures).
	cargo test --locked

fmt: ## Format the source.
	cargo fmt

fmt-check: ## Fail if the source is not formatted.
	cargo fmt --check

lint: ## Clippy, with warnings as errors.
	cargo clippy --locked --all-targets -- -D warnings

check: fmt-check lint test ## Everything CI runs.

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
		DUSTER_RELEASE=1 cargo build --release --locked --target $$target || exit 1; \
		mkdir -p $(STAGE)/$$arch || exit 1; \
		cp target/$$target/release/duster LICENSE README.md $(STAGE)/$$arch/ || exit 1; \
		tar -czf $(DIST)/duster_$(VERSION)_darwin_$$arch.tar.gz -C $(STAGE)/$$arch duster LICENSE README.md || exit 1; \
	done
	shasum -a 256 $(DIST)/*.tar.gz | sed 's#  $(DIST)/#  #' > $(DIST)/checksums.txt
	@cat $(DIST)/checksums.txt

clean: ## Remove build output and temporary files.
	cargo clean
	rm -rf $(DIST) tmp
