# `rlibtorrent` Agent & Contributor Standards

`rlibtorrent` provides safe, idiomatic Rust bindings (`frostwire-rlibtorrent`)
over libtorrent `RC_2_1` (`frostwire-rlibtorrent-sys`) with 100% API and test
parity against FrostWire's `jlibtorrent`. It follows the shared FrostWire /
CloudLLM-ai Rust engineering bar.

## Required reading before making changes

- [skills/README.md](skills/README.md) — index of all engineering, concurrency,
  fuzzing, benchmarking, performance-review, and release-pipeline skills.
- [skills/rust-engineer.md](skills/rust-engineer.md) — mandatory house Rust
  coding, documentation, testing, and changelog standards.
- [docs/DESIGN.md](docs/DESIGN.md) and [docs/BUILD.md](docs/BUILD.md) —
  workspace architecture, C++ shim contract, and build requirements.
- [docs/PARITY.md](docs/PARITY.md) — CI-enforced 100% JLibtorrent API & test
  parity ledger.

## Hard invariants

- **Safe public API**: isolate all `unsafe` FFI calls strictly to the
  `rlibtorrent-sys` boundary with explicit `// SAFETY:` comments; never expose
  raw pointers or unsound invariants in `frostwire-rlibtorrent`.
- **100% public documentation**: `make doc` (`RUSTDOCFLAGS="-D warnings"`) and
  `make doc-coverage` must stay at 100%.
- **Tests in `tests/`**: integration tests live in `rlibtorrent/tests/`,
  loopback-only with no external internet access.
- **100% JLibtorrent parity**: `make parity-check` (`todo == 0`, justified
  `n/a` rows, synced `docs/PARITY.md` and `README.md`) and
  `tests/test_parity_ledger.rs` must stay green.
- **Generated & vendored files in sync**: `make generate-check` and
  `make vendor-subset-check` must stay green.
- **Line coverage never drops**: `make coverage` must stay at or above
  `COVERAGE_FLOOR`.
- **Dependency hygiene**: `make deny` clean against `deny.toml`.
- **Granular commits**: one logical concern per commit; verify `make clippy`
  and `make gates` before committing; never push or tag without maintainer
  authorization.
