---
name: release-pipeline
description: FrostWire rlibtorrent release engineering pipeline. Gates, generated-table checks, vendor-subset checks, 100% JLibtorrent parity verification, 100% doc coverage, benchmarks, dual independent review, tagging, and crates.io publishing of frostwire-rlibtorrent-sys and frostwire-rlibtorrent.
triggers:
  - release rlibtorrent
  - ship rlibtorrent
  - rlibtorrent release
  - publish rlibtorrent
  - release pipeline
  - version bump
---

# `rlibtorrent` Release Pipeline

Every release runs these phases in order. Any skipped phase requires an
explicit owner exception recorded in MentisDB and in the release notes.
Evidence always comes from fresh command output, never memory. Read
`skills/rust-engineer.md`, `docs/BUILD.md`, and `docs/DESIGN.md` before
starting.

## Phase 0 — Re-anchor and scope

1. Work from `~/workspace/frostwire-rlibtorrent` on `master`. Bootstrap MentisDB
   (`frostwire` chain) and check recent context.
2. Run `git status --short --branch` and `git pull --rebase`. Never stage
   unrelated files (`git add -A` is forbidden).
3. Verify the `vendor/libtorrent` submodule matches the target upstream
   `RC_2_1` commit and that `make vendor-subset-check` is clean.
4. Check published versions on crates.io rather than trusting local tags:
   ```bash
   curl -s -A "rlibtorrent-release" https://crates.io/api/v1/crates/frostwire-rlibtorrent-sys
   curl -s -A "rlibtorrent-release" https://crates.io/api/v1/crates/frostwire-rlibtorrent
   ```
5. Review `git log <last-tag>..HEAD` against `CHANGELOG.md`. Every user-visible
   commit must be recorded in `CHANGELOG.md` sorted by impact.

## Phase 1 — Gates (must all pass locally)

Run `rustup update stable` first so local lints match CI:

```bash
make clippy             # fmt + clippy --workspace --all-targets -- -D warnings
make gates              # fmt-check, lint, test, examples, doc, generate-check, vendor-subset-check, parity-check (100%), coverage (>= 90%)
make doc-coverage       # 100% public rustdoc coverage on frostwire-rlibtorrent
make deny               # cargo-deny advisories, licenses, bans, sources
make package-check      # builds both crate tarballs cleanly
make run-examples       # runs all offline loopback examples
make fuzz-build         # builds cargo-fuzz targets (nightly)
```

Confirm live parity against the source-of-truth JLibtorrent checkout:

```bash
python3 tools/gen_parity.py --check --require-100 --jlibtorrent ~/workspace/frostwire-jlibtorrent
```

## Phase 2 — Benchmarks

Run Criterion hot-path benchmarks whenever FFI, alert dispatch, settings, or
session wrappers changed:

```bash
make bench
```

## Phase 3 — Dual independent review

Run two independent read-only reviews of `git diff <last-tag>..HEAD`:
1. **Safety / FFI / adversarial**: every `unsafe` boundary in
   `rlibtorrent-sys` and `rlibtorrent`, null/lifetime/alignment invariants,
   C++ exception boundary safety in `rlibtorrent-sys/native/`, `deny.toml`
   ignores, and packaged tarball contents (`cargo package --list`).
2. **Correctness / JLibtorrent parity & performance**: alert field decoding,
   enum/constant parity, session/handle lifecycles, test coverage, and parity
   ledger integrity.

Fix all Critical, High, and Medium findings in granular commits and re-run
Phase 1 before tagging.

## Phase 4 — Version bump, tag, and publish

1. Push `master` and watch all GitHub Actions runs (`CI`, `audit`) to green on
   Linux x86_64, Linux arm64, and macOS arm64:
   ```bash
   gh run list --branch master --limit 5
   gh run watch <id> --exit-status
   ```
2. Commit the version bump across workspace `Cargo.toml` / member manifests,
   `Cargo.lock`, and `CHANGELOG.md` as `release: vX.Y.Z`, push `master`, and
   wait for CI to go green on the exact release commit.
3. Tag and push the annotated tag:
   ```bash
   git tag -a vX.Y.Z -m "frostwire-rlibtorrent vX.Y.Z" <sha>
   git push origin vX.Y.Z
   ```
4. Create the GitHub Release and verify it is neither draft nor prerelease:
   ```bash
   gh release create vX.Y.Z --title "frostwire-rlibtorrent vX.Y.Z" --notes-file <notes> --verify-tag
   gh release view vX.Y.Z --json isDraft,isPrerelease
   ```
5. Publish from a **clean detached worktree** of the tag in dependency order
   (`frostwire-rlibtorrent-sys` first, then `frostwire-rlibtorrent` after the
   index reflects `-sys`):
   ```bash
   git worktree add --detach /tmp/rlibtorrent-publish vX.Y.Z
   (cd /tmp/rlibtorrent-publish && cargo publish -p frostwire-rlibtorrent-sys)
   # Wait until crates.io index serves frostwire-rlibtorrent-sys X.Y.Z
   (cd /tmp/rlibtorrent-publish && cargo publish -p frostwire-rlibtorrent)
   git worktree remove --force /tmp/rlibtorrent-publish
   ```
6. Verify live publication on crates.io and `docs.rs` for both crates.

## Phase 5 — Post-release audit

- Confirm `git status --short --branch` is clean.
- Append a MentisDB `Summary` checkpoint (`frostwire` chain) recording the
  release commit, tag, CI run IDs, crates.io versions, coverage, and parity
  counts.
