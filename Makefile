# Makefile for rlibtorrent. `make` lists the commands.
#
# Every build, test and CI job goes through these targets. Nothing is committed unless `make clippy` is
# clean, and `make gates` is what CI runs. libtorrent is built from the subset bundled in rlibtorrent-sys/libtorrent (copied from the vendor/libtorrent submodule) by
# rlibtorrent-sys/build.rs (see docs/BUILD.md for Boost and OpenSSL).
.PHONY: lt-docs help build check test doc fmt fmt-check lint clippy coverage gates generate generate-check parity \
	parity-check examples run-examples deny doc-coverage bench fuzz-build vendor-subset vendor-subset-check package-check msrv release clean

default: help

CARGO ?= /usr/bin/env cargo
# CI passes CARGO_FLAGS=--locked so a stale Cargo.lock fails instead of being rewritten.
CARGO_FLAGS ?=
# A ratchet: raise it when coverage rises, never lower it.
COVERAGE_FLOOR ?= 93
# The oldest Rust that Cargo.toml promises.
MSRV = $(shell sed -n 's/^rust-version = "\(.*\)"/\1/p' Cargo.toml)
JLIBTORRENT ?= $(HOME)/workspace/frostwire-jlibtorrent

help: ## List the commands
	@grep -E '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*## "}; {printf "  make %-16s %s\n", $$1, $$2}'

build: ## Build the workspace (builds libtorrent and the shim the first time)
	$(CARGO) build --workspace $(CARGO_FLAGS)

check: ## Type-check everything without linking
	$(CARGO) check --workspace --all-targets $(CARGO_FLAGS)

test: ## Unit-free: integration tests under tests/ and doc-tests (loopback only, no internet)
	$(CARGO) test --workspace $(CARGO_FLAGS)

doc: ## API documentation; rustdoc warnings are errors
	RUSTDOCFLAGS="-D warnings" $(CARGO) doc --workspace --no-deps $(CARGO_FLAGS)

fmt: ## Format the code
	$(CARGO) fmt --all

fmt-check:
	$(CARGO) fmt --all --check

lint:
	$(CARGO) clippy --workspace --all-targets $(CARGO_FLAGS) -- -D warnings

clippy: fmt lint ## Strict lint (fails on any warning). Must be clean before every commit

generate: ## Regenerate the tables derived from libtorrent's headers and rlt.h
	python3 tools/gen_sys.py
	python3 tools/gen_alert_types.py
	python3 tools/gen_alert_fields.py
	python3 tools/gen_settings.py
	python3 tools/lt_rust_docs.py
	$(CARGO) fmt --all

lt-docs: ## Refresh docs/lt-docs.json (libtorrent's doc comments as Markdown) with jlibtorrent's tools/lt_docs.py (JLIBTORRENT=<checkout>)
	python3 $(JLIBTORRENT)/tools/lt_docs.py export --libtorrent vendor/libtorrent --out docs/lt-docs.json

generate-check: ## Fail when a generated file differs from what the generators write now
	python3 -m unittest discover -s tools/tests
	python3 tools/check_generated.py

vendor-subset: ## Refresh rlibtorrent-sys/libtorrent (the sources shipped to crates.io) from the submodule; commit the result
	tools/vendor_subset.sh

vendor-subset-check: ## Fail when the bundled libtorrent subset differs from the submodule
	tools/vendor_subset_check.sh

package-check: ## Package both crates and build them from the tarballs (what crates.io users get; never publishes)
	$(CARGO) package --workspace --allow-dirty

parity: ## Regenerate docs/PARITY.md and README parity badge/report from jlibtorrent (JLIBTORRENT=<checkout>)
	python3 tools/gen_parity.py --jlibtorrent $(JLIBTORRENT)

parity-check: ## Fail when parity files/README are stale, any n/a is unjustified, or any todo remains
	python3 tools/gen_parity.py --check --require-100

coverage: ## Line coverage of the Rust code, fails below COVERAGE_FLOOR
	$(CARGO) llvm-cov --workspace --summary-only --fail-under-lines $(COVERAGE_FLOOR) \
		--ignore-filename-regex 'rlibtorrent-sys/'

examples: ## Build every example (CI does this; they are also built by `make test`)
	$(CARGO) build --workspace --examples $(CARGO_FLAGS)

# The examples that need no network (they use loopback). The ones that take arguments for the real network
# are only built, never run, by CI.
OFFLINE_EXAMPLES ?= create_torrent v1_vs_v2 download_from_file download_magnet monitor_alerts priorities save_session resume_session \
	dht_announce dht_immutable_item dht_mutable_item mutable_torrent web_seeds network_info ip_filter scrape_bloom_filter

run-examples: ## Run the offline examples (loopback only)
	@for e in $(OFFLINE_EXAMPLES); do \
		echo "== $$e"; $(CARGO) run -q -p frostwire-rlibtorrent --example $$e $(CARGO_FLAGS) || exit 1; \
	done

# A check links nothing, so an empty RLT_PREBUILT_DIR saves building libtorrent. Only the libraries: tests and
# benchmarks may need a newer Rust (criterion does).
msrv: ## Type-check the libraries with the oldest Rust that Cargo.toml promises (needs that toolchain)
	mkdir -p target/msrv/no-libtorrent
	RLT_PREBUILT_DIR=$(CURDIR)/target/msrv/no-libtorrent CARGO_TARGET_DIR=target/msrv \
		$(CARGO) +$(MSRV) check --workspace --lib --locked

deny: ## Check dependencies against deny.toml (advisories, licenses, bans, sources); needs cargo-deny
	cargo deny --locked check

doc-coverage: ## Fail unless every public item of rlibtorrent is documented (rustdoc --show-coverage is unstable: RUSTC_BOOTSTRAP=1 lets the stable toolchain run it, no nightly needed)
	RUSTC_BOOTSTRAP=1 $(CARGO) rustdoc -p frostwire-rlibtorrent --lib $(CARGO_FLAGS) -- -Z unstable-options --show-coverage --output-format json
	python3 tools/doc_coverage.py target/doc/rlibtorrent.json

gates: fmt-check lint test examples doc generate-check vendor-subset-check parity-check coverage ## What CI runs

bench: ## Criterion benchmarks
	$(CARGO) bench -p frostwire-rlibtorrent --bench hot_paths $(CARGO_FLAGS)

fuzz-build: ## Build the cargo-fuzz targets (needs nightly and cargo-fuzz)
	cd rlibtorrent/fuzz && $(CARGO) +nightly fuzz build

release: ## Plan the release of VERSION on every channel; GO=1 does the steps that are left (tools/release.py)
	@test -n "$(VERSION)" || (echo "usage: make release VERSION=0.3.0 [GO=1]"; exit 2)
	JLIBTORRENT=$(JLIBTORRENT) python3 tools/release.py --version $(VERSION) $(if $(GO),--go) $(if $(CARD),--card)

clean: ## Remove build artifacts (the libtorrent build is inside target/)
	$(CARGO) clean
