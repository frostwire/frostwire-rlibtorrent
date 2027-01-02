# rlibtorrent design

Repository: <https://github.com/frostwire/frostwire-rlibtorrent> (crates.io packages `frostwire-rlibtorrent-sys` and `frostwire-rlibtorrent`; the libraries are named `rlibtorrent_sys` and `rlibtorrent`).

rlibtorrent is jlibtorrent for Rust: the same API shape, over the same C++ libtorrent, at the same
pinned revision. The Java API is the specification; `docs/PARITY.md` is the ledger that tracks every
public type, method and constant against it.

## Decision

Two crates over a small C ABI that we write and own.

```
rlibtorrent          safe, idiomatic Rust API (SessionManager, TorrentHandle, Alert, SettingsPack, ...)
  `-- rlibtorrent-sys   unsafe FFI: extern "C" declarations + build.rs
        `-- native/rlt.h, native/rlt.cpp   the C ABI shim (this is what SWIG was for jlibtorrent)
              `-- libtorrent/               bundled subset of the vendor/libtorrent submodule (pinned ea4ff35e0, RC_2_1)
```

libtorrent is C++ with templates, `shared_ptr`, virtual alert classes, `std::function` callbacks and
Boost types in its headers. None of that crosses an FFI boundary directly, so something has to flatten
it into plain functions and plain structs. The shim does that, once, in about the same shape for every
area: opaque heap handles, `rlt_` prefixed functions, plain-old-data out structs, no exceptions escaping
(every entry point catches and returns an error code plus a message).

### Why not the alternatives

- **libtorrent's own `bindings/c`**: it exists, but covers a small part of the API (session, a subset of
  settings, a few alerts, add_torrent_params basics). It has no DHT items, create_torrent, IP filter,
  torrent_info access, per-torrent state, or I2P. We would write a shim for everything missing anyway,
  and carry two ABIs. We read it for naming and ownership ideas only.
- **cxx**: needs the C++ side to expose types it can bridge (no `shared_ptr<const torrent_info>` as a
  first-class value across the bridge for foreign types, no Boost, no virtual hierarchy). We would still
  hand-write a C++ shim of the same size, plus pay for `cxx-build`, `cxx` and `codespan` in the dependency
  tree and a second code generator in the build.
- **autocxx / bindgen**: libtorrent's headers pull in Boost.Asio, `std::variant`, `span`, templated
  `strong_typedef`s and `aux_` internals. bindgen output on that is unusable or unstable across Boost
  versions, and the resulting API would be unsafe C++ semantics leaking into Rust (move-only handles,
  exceptions through FFI). Build cost is also the highest.
- **A pure Rust engine**: out of scope (v1/v2/hybrid, DHT, I2P, uTP, SSL torrents, the disk subsystem).

A hand-written C ABI costs us a few thousand lines of C++ that mirror what SWIG generated, but it keeps
the dependency list at zero Rust crates, makes ownership explicit at every call, and the unsafe surface is
exactly the declarations in `rlibtorrent-sys`.

## Build

`rlibtorrent-sys/build.rs` drives CMake directly with `std::process::Command` (no `cmake` or `cc` crate):

1. configure `native/CMakeLists.txt`, which does `add_subdirectory(rlibtorrent-sys/libtorrent)` (static,
   `-Dbuild_tests=OFF -Dbuild_examples=OFF -Dbuild_tools=OFF -Dpython-bindings=OFF -Dstatic_runtime=OFF`)
   and builds `rlt` (our shim) as a static library;
2. build and install into `OUT_DIR`;
3. emit `cargo:rustc-link-search` / `rustc-link-lib=static=...` for `rlt`, `torrent-rasterbar`,
   `try_signal`, then OpenSSL (`ssl`, `crypto`), the C++ standard library (`c++` on macOS, `stdc++` on
   Linux) and the platform libraries libtorrent needs (`ws2_32`, `iphlpapi`, `crypt32`, `bcrypt` on
   Windows; `SystemConfiguration`, `CoreFoundation` on macOS).

Dependencies the host must provide: a C++17 compiler, CMake >= 3.16, Boost headers (libtorrent 2.1 is
header-only against Boost; `BOOST_ROOT` or the system package), OpenSSL development files
(`OPENSSL_ROOT_DIR` honoured). A Cargo feature `vendored-openssl` is a later option; it is not default
because it would drag in a build dependency.

Environment overrides: `RLT_LIBTORRENT_DIR` (use another checkout), `RLT_PREBUILT_DIR` (link an already
built tree, so developers and CI can cache the slow part), `BOOST_ROOT`, `OPENSSL_ROOT_DIR`.

Platform plan: Linux x86_64 and arm64 and macOS arm64 are built in CI from the first commit. macOS x86_64 is
the same job on an Intel runner. Windows x86_64 (MSVC, dynamic CRT, Boost and OpenSSL from vcpkg's
`x64-windows-static-md` triplet) is built and tested in CI. Android/iOS are out of scope
for now. libtorrent builds take several minutes, so CI caches the CMake build directory keyed on the
submodule revision and the shim sources.

## Safe API shape

- `Session` (jlibtorrent `SessionManager`/`SessionHandle`): owns the native session; `Send + Sync`.
  libtorrent's `session` is thread-safe (it posts every call to its io thread), so sharing `&Session` is sound.
  The shim never exposes `session_proxy` ordering hazards: `Drop` destroys the session on the dropping thread.
- `TorrentHandle`: a copy of `lt::torrent_handle` (a weak reference into the session). Cheap to clone,
  `Send + Sync`, every method is valid after the torrent was removed and returns `Error::InvalidHandle`.
- `TorrentInfo`: owns a `shared_ptr<const torrent_info>` (the jlibtorrent `torrent_info_ref` lesson: never
  hold a raw pointer into a torrent that can be removed under you). Immutable, `Send + Sync`.
- `AddTorrentParams`: a builder that owns an `add_torrent_params`; consumed by `Session::add_torrent`.
- `SettingsPack`: an owned pack; settings are addressed by generated typed constants
  (`settings::DOWNLOAD_RATE_LIMIT`) produced by `tools/gen_settings.py` from `settings_pack.hpp` so a
  revision bump regenerates them and the parity ledger flags drift.
- Alerts: `Session::pop_alerts()` makes one FFI call, the shim converts the alert queue into a flat array
  of POD records (type id, category, message, timestamp, torrent handle, plus typed payload slots), and the
  Rust side builds an owned `Alert` enum from it. Alerts are owned values with no lifetime tied to the
  native queue, so they can be moved across threads. `AlertMask`/`AlertType` mirror libtorrent's ids.
- Errors: one `Error` enum (`Libtorrent { code, category, message }`, `InvalidHandle`, `InvalidArgument`,
  `Io`, `Decode`), hand-written, no `thiserror`/`anyhow`. No panics across the boundary and no unwinding
  into C++ (shim functions are `noexcept`-wrapped).
- Strings are UTF-8 on the Rust side; bytes (info hashes, keys, resume data, piece data) are `Vec<u8>`/slices.
- Callbacks (jlibtorrent `AlertListener`) are a Rust layer on top of polling: a listener registry driven by
  a user-chosen thread or by the optional `Session::spawn_alert_loop`. No C++ callback into Rust is needed.

## Unsafe policy

`unsafe` lives in `rlibtorrent-sys` (declarations) and in a small number of modules of `rlibtorrent`
(`ffi_util`: C string and buffer conversion, handle wrappers with `Drop`). Each block carries a `SAFETY:`
comment naming the invariant. `#![deny(unsafe_op_in_unsafe_fn)]`, and `#![forbid(unsafe_code)]` on every
module that does not need it.

## Quality bars

- `make clippy` clean before every commit; `make gates` = fmt-check, clippy `-D warnings`, tests, doc-tests,
  coverage floor (ratchet in the Makefile).
- Tests are integration tests under `rlibtorrent/tests/` (no inline `#[cfg(test)]`). The vertical slice test
  runs two sessions in one process over loopback with no internet: DHT, LSD, UPnP, NAT-PMP and trackers off.
- Rustdoc on every public item with a doc-test example; `missing_docs = deny`.
- Own parsers of untrusted input get cargo-fuzz targets under `fuzz/`; Criterion benches cover alert polling
  and status snapshots.
- `docs/PARITY.md` is generated by `tools/gen_parity.py` from the jlibtorrent sources; a test fails when the
  committed ledger is stale or a row has no status.

## Licensing

rlibtorrent is MIT, Copyright FrostWire, LLC. libtorrent is BSD-3-Clause (Arvid Norberg); its notice stays with
the submodule and is reproduced in `THIRD_PARTY.md` when binaries or headers are redistributed.

## Deviations from this design, found while building it

- **ABI 4.** libtorrent is built with `deprecated-functions=off`, which selects TORRENT_ABI_VERSION 100 (>= 4).
  In that API `torrent_info` no longer holds trackers, comment, creator, creation date, DHT nodes or web
  seeds; they live on `add_torrent_params` (from `load_torrent_file`/`load_torrent_buffer`). The shim's
  `rlt_tinfo` therefore carries the `torrent_info` and the parsed params; the fields are empty for a
  `TorrentInfo` taken from a live torrent handle.
- **Errors.** `Error::Libtorrent` carries the message only (the shim keeps a thread-local last-error
  string); error codes of alerts are exposed as `<name>` and `<name>_message` fields.
- **Alerts.** Besides the typed `AlertKind` variants, every alert carries all of its public members as named
  fields. The extraction code is generated from `alert_types.hpp` (`tools/gen_alert_fields.py`), so all 98
  alert types deliver their data without a hand-written decoder. Vector members that need structure
  (peer info, status arrays, DHT stats) are decoded by hand.
- **`SessionManager`.** libtorrent's alert queue has one consumer, so `SessionManager` owns it (a dispatcher
  thread) and fans alerts out to listeners; `fetch_magnet` and live statistics are built on that.
- **Generated tables.** `ffi.rs` (from `rlt.h`), alert names and ids, alert fields and setting names are
  generated and checked by `make generate-check`; the parity ledger is generated from the Java sources.
- **WebTorrent.** CI initializes the nested libdatachannel submodule and runs `test_webtorrent` with
  the `webtorrent` feature enabled. See [BUILD.md](BUILD.md) for local setup.
- **Not done yet.** Custom plugins/extensions written in Rust,
  macOS x86_64 builds, an end-to-end I2P test (it needs an I2P router).

