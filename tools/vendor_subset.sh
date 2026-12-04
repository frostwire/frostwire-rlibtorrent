#!/bin/sh
# Copies the part of the vendor/libtorrent submodule that rlibtorrent-sys builds into
# rlibtorrent-sys/libtorrent/, the tree that ships in the crates.io package (the submodule itself is
# 16 MB and not part of a package). Run `make vendor-subset` after moving the submodule pin and commit the
# result; CI fails (`make vendor-subset-check`) when the copy differs from the submodule.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
SRC="$ROOT/vendor/libtorrent"
DST="$ROOT/rlibtorrent-sys/libtorrent"
[ -f "$SRC/CMakeLists.txt" ] || { echo "run: git submodule update --init vendor/libtorrent" >&2; exit 1; }
[ -f "$SRC/deps/try_signal/try_signal.cpp" ] || { echo "run: git -C vendor/libtorrent submodule update --init deps/try_signal" >&2; exit 1; }
rm -rf "$DST"
mkdir -p "$DST/deps" "$DST/bindings" "$DST/examples"
cp -R "$SRC/src" "$SRC/include" "$SRC/cmake" "$DST/"
cp "$SRC/CMakeLists.txt" "$SRC/LibtorrentRasterbarConfig.cmake.in" "$SRC/LICENSE" "$SRC/COPYING" "$SRC/AUTHORS" "$DST/"
cp "$SRC/bindings/CMakeLists.txt" "$DST/bindings/"
cp -R "$SRC/examples/cmake" "$DST/examples/"
mkdir -p "$DST/deps/try_signal"
for f in CMakeLists.txt LICENSE README.rst signal_error_code.cpp signal_error_code.hpp try_signal.cpp \
	try_signal.hpp try_signal_mingw.hpp try_signal_msvc.hpp try_signal_posix.hpp; do
	cp "$SRC/deps/try_signal/$f" "$DST/deps/try_signal/"
done
git -C "$SRC" rev-parse HEAD > "$DST/REVISION"
echo "bundled libtorrent $(cat "$DST/REVISION") into $DST"
