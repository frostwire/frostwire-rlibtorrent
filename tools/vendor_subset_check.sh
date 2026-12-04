#!/bin/sh
# Fails when rlibtorrent-sys/libtorrent differs from what tools/vendor_subset.sh would copy from the submodule.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
tools/vendor_subset.sh >/dev/null
if ! git diff --quiet -- rlibtorrent-sys/libtorrent || [ -n "$(git ls-files --others --exclude-standard rlibtorrent-sys/libtorrent)" ]; then
	echo "rlibtorrent-sys/libtorrent is stale: run 'make vendor-subset' and commit the result" >&2
	exit 1
fi
