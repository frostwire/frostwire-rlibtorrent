# Building rlibtorrent

`rlibtorrent-sys/build.rs` builds the pinned libtorrent (the subset bundled in `rlibtorrent-sys/libtorrent`,
copied from the `vendor/libtorrent` git submodule; see "Pinned libtorrent") and the
`rlt` C ABI shim (`rlibtorrent-sys/native/rlt.cpp`) from source with CMake, as static libraries, then links
them into your binary. Nothing is downloaded at build time.

```
git clone --recurse-submodules https://github.com/frostwire/frostwire-rlibtorrent
cd frostwire-rlibtorrent
make build        # first run compiles libtorrent (about 1 minute on 16 cores)
make test
```

The submodule is only needed to refresh the bundled sources and for the generators (`git submodule update
--init vendor/libtorrent`, then `git -C vendor/libtorrent submodule update --init deps/try_signal`); building
needs no submodule. The WebTorrent nested submodule `vendor/libtorrent/deps/libdatachannel` is only needed for
the `webtorrent` feature (off by default, not bundled in the crates.io package): exercise the loopback tracker tests with

```sh
git -C vendor/libtorrent submodule update --init --recursive deps/libdatachannel
RLT_LIBTORRENT_DIR="$PWD/vendor/libtorrent" cargo test --locked --features webtorrent --test test_webtorrent
```

The WebTorrent build uses header-only Boost.JSON. It requires a Boost release that supports this mode.

## What the host must provide

| Need | Why | Notes |
|---|---|---|
| C++17 compiler | libtorrent and the shim | clang (macOS), gcc 9+ or clang (Linux), MSVC 2019+ (Windows; CI uses the latest Visual Studio) |
| CMake >= 3.16 | drives the libtorrent build | `cmake` must be on `PATH` |
| Boost headers (>= 1.7x) | libtorrent 2.1 is header-only against Boost (Asio, Beast, etc.) | system package or `BOOST_ROOT` |
| OpenSSL development files (1.1.1 or 3.x) | TLS for HTTPS trackers, SSL torrents, hashing | system package or `OPENSSL_ROOT_DIR` |
| Python 3 | only for the generators in `tools/` (`make generate`, `make parity`) | not needed to build |
| Ruby | standard YAML parser only for the workflow tests in `make generate-check` | not needed to build |

Per platform:

- **macOS**: `brew install cmake boost openssl@3`. `build.rs` finds Homebrew's `/opt/homebrew` (or
  `/usr/local`) Boost and `openssl@3` automatically.
- **Debian/Ubuntu**: `sudo apt-get install build-essential cmake libboost-dev libssl-dev`.
- **Fedora**: `sudo dnf install gcc-c++ cmake boost-devel openssl-devel`.
- **Windows** (MSVC, x86_64; built and tested in CI): Boost headers and OpenSSL from vcpkg as static libraries
  against the dynamic CRT, which is how Rust's MSVC target links:
  `vcpkg install --triplet x64-windows-static-md boost-asio boost-crc boost-multi-index boost-optional
  boost-system boost-variant boost-pool boost-logic boost-multiprecision boost-ptr-container boost-json openssl`,
  then set `CMAKE_PREFIX_PATH`, `BOOST_ROOT` and `OPENSSL_ROOT_DIR` to `<vcpkg>/installed/x64-windows-static-md`.
  CMake's default Visual Studio generator works; `build.rs` builds its Release configuration.

## Environment overrides

| Variable | Effect |
|---|---|
| `BOOST_ROOT` | extra prefix searched for Boost |
| `OPENSSL_ROOT_DIR` | OpenSSL prefix (defaults to Homebrew's `openssl@3` when present) |
| `CMAKE_PREFIX_PATH` | extra CMake prefixes |
| `RLT_LIBTORRENT_DIR` | build against another libtorrent checkout instead of the bundled `rlibtorrent-sys/libtorrent` |
| `RLT_PREBUILT_DIR` | link an already-built CMake tree (skips the slow part; used for caching) |
| `NUM_JOBS` | parallel jobs (Cargo sets it) |

Linking: the libraries are static (`rlt`, `torrent-rasterbar`, optionally `try_signal`); OpenSSL is linked as
CMake found it (shared on macOS and Linux by default, static `libssl.lib`/`libcrypto.lib` with the vcpkg triplet above); the C++ standard library is `c++` on macOS and
`stdc++` elsewhere; macOS also links the `SystemConfiguration`, `CoreFoundation` and `Security` frameworks.

## Pinned libtorrent

`vendor/libtorrent` is pinned to `ea4ff35e0` (libtorrent 2.1.3 plus fixes, RC_2_1 of 2027-01-02).
libtorrent is built with
`deprecated-functions=off`, which selects ABI version 100 (>= 4): the 2.1 API where the `.torrent` fields
outside the info dictionary (trackers, comment, creator, DHT nodes, web seeds) live on `add_torrent_params`,
not on `torrent_info`. After bumping the submodule run `make vendor-subset lt-docs generate` and commit the results;
the settings and alert tests fail until you do.

The crates.io package cannot carry the 16 MB submodule (10 MB limit), so `rlibtorrent-sys/libtorrent/` holds
the part the build compiles (`src/`, `include/`, `CMakeLists.txt`, `cmake/`, `deps/try_signal`, the licenses;
about 1.3 MB compressed) and `rlibtorrent-sys/libtorrent/REVISION` records the commit. After moving the pin run
`make vendor-subset` and commit the result; `make vendor-subset-check` (part of `make gates`) fails when the
copy is stale.

## Quality gates

`make gates` runs: `fmt-check`, clippy with `-D warnings`, all tests and doc-tests, `cargo doc` with
warnings as errors, `generate-check`, `parity-check` and the coverage floor.
