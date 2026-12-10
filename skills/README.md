# `rlibtorrent` Engineering Skills

Shared Rust engineering skills and release standards for `rlibtorrent`
(`frostwire-rlibtorrent` and `frostwire-rlibtorrent-sys`), aligned with
`frostwire-dht`, `mentischat`, and `mentisdb`.

| Skill | When to load |
|---|---|
| [rust-engineer.md](rust-engineer.md) | Every code, test, API, or changelog change (100% rustdoc, tests in `tests/`, granular commits, safe wrappers over FFI) |
| [rust-concurrency-patterns.md](rust-concurrency-patterns.md) | Session/alert polling, thread safety (`Send`/`Sync`), async integration, and shutdown |
| [rust-fuzzing.md](rust-fuzzing.md) | Adding or updating `rlibtorrent/fuzz` targets (`make fuzz-build`) and triaging crashes |
| [rust-criterion-benchmarking.md](rust-criterion-benchmarking.md) | Writing or comparing Criterion benchmarks (`make bench`) |
| [rust-performance-reviewer.md](rust-performance-reviewer.md) | Auditing FFI overhead, alert conversion, buffer copies, and hot paths |
| [release-pipeline.md](release-pipeline.md) | Cutting a release, tagging, publishing both workspace crates to crates.io, and post-release verification |

See also [docs/DESIGN.md](../docs/DESIGN.md), [docs/BUILD.md](../docs/BUILD.md),
and [docs/PARITY.md](../docs/PARITY.md) for the CI-enforced 100% JLibtorrent
parity ledger.
