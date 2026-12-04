# Building rlibtorrent

`rlibtorrent-sys/build.rs` builds the pinned libtorrent (the `vendor/libtorrent` git submodule) and the
`rlt` C ABI shim (`rlibtorrent-sys/native/rlt.cpp`) from source with CMake, as static libraries, then links
them into your binary. Nothing is downloaded at build time.

```
git clone --recurse-submodules https://github.com/frostwire/frostwire-rlibtorrent
cd frostwire-rlibtorrent
make build        # first run compiles libtorrent (about 1 minute on 16 cores)
make test
```

If you cloned without `--recurse-submodules`: `git submodule update --init vendor/libtorrent`.
(The WebTorrent nested submodule `vendor/libtorrent/deps/libdatachannel` is only needed for the `webtorrent`
feature, which is not enabled by default.)

## What the host must provide

| Need | Why | Notes |
|---|---|---|
| C++17 compiler | libtorrent and the shim | clang (macOS), gcc 9+ or clang (Linux), MSVC 2019+ (Windows, untested) |
| CMake >= 3.16 | drives the libtorrent build | `cmake` must be on `PATH` |
| Boost headers (>= 1.7x) | libtorrent 2.1 is header-only against Boost (Asio, Beast, etc.) | system package or `BOOST_ROOT` |
| OpenSSL development files (1.1.1 or 3.x) | TLS for HTTPS trackers, SSL torrents, hashing | system package or `OPENSSL_ROOT_DIR` |
| Python 3 | only for the generators in `tools/` (`make generate`, `make parity`) | not needed to build |

Per platform:

- **macOS**: `brew install cmake boost openssl@3`. `build.rs` finds Homebrew's `/opt/homebrew` (or
  `/usr/local`) Boost and `openssl@3` automatically.
- **Debian/Ubuntu**: `sudo apt-get install build-essential cmake libboost-dev libssl-dev`.
- **Fedora**: `sudo dnf install gcc-c++ cmake boost-devel openssl-devel`.
- **Windows**: written for MSVC with static CRT; not verified yet (see the platform plan in `DESIGN.md`).

## Environment overrides

| Variable | Effect |
|---|---|
| `BOOST_ROOT` | extra prefix searched for Boost |
| `OPENSSL_ROOT_DIR` | OpenSSL prefix (defaults to Homebrew's `openssl@3` when present) |
| `CMAKE_PREFIX_PATH` | extra CMake prefixes |
| `RLT_LIBTORRENT_DIR` | build against another libtorrent checkout instead of `vendor/libtorrent` |
| `RLT_PREBUILT_DIR` | link an already-built CMake tree (skips the slow part; used for caching) |
| `NUM_JOBS` | parallel jobs (Cargo sets it) |

Linking: the libraries are static (`rlt`, `torrent-rasterbar`, optionally `try_signal`); OpenSSL is linked as
CMake found it (shared on macOS and Linux by default); the C++ standard library is `c++` on macOS and
`stdc++` elsewhere; macOS also links the `SystemConfiguration` and `CoreFoundation` frameworks.

## Pinned libtorrent

`vendor/libtorrent` is pinned to `2fdc87690` (libtorrent 2.1.2 plus fixes, RC_2_1), the same revision as
`LIBTORRENT_REVISION` in jlibtorrent's `swig/build-utils.shinc`. libtorrent is built with
`deprecated-functions=off`, which selects ABI version 100 (>= 4): the 2.1 API where the `.torrent` fields
outside the info dictionary (trackers, comment, creator, DHT nodes, web seeds) live on `add_torrent_params`,
not on `torrent_info`. After bumping the submodule run `make generate` and commit the regenerated tables;
the settings and alert tests fail until you do.

## Quality gates

`make gates` runs: `fmt-check`, clippy with `-D warnings`, all tests and doc-tests, `cargo doc` with
warnings as errors, `generate-check`, `parity-check` and the coverage floor.
