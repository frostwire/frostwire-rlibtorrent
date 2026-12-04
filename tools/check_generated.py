#!/usr/bin/env python3
"""Fail when a generated file is stale: snapshot them, run `make generate`, compare."""
import difflib
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GENERATED = [
    "rlibtorrent-sys/src/ffi.rs",
    "rlibtorrent-sys/native/rlt_alert_names.inc",
    "rlibtorrent-sys/native/rlt_alert_fields.inc",
    "docs/alert-fields.tsv",
    "rlibtorrent/src/alert/type_ids.rs",
    "rlibtorrent/src/settings/names.rs",
    "rlibtorrent/src/stats.rs",
    "rlibtorrent/src/torrent_status.rs",
    "rlibtorrent/src/torrent_handle.rs",
    "rlibtorrent/src/alert/mod.rs",
]


def read(path):
    with open(os.path.join(ROOT, path), encoding="utf-8") as f:
        return f.read()


def main():
    before = {p: read(p) for p in GENERATED}
    subprocess.run(["make", "--no-print-directory", "generate"], cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
    stale = False
    for p in GENERATED:
        after = read(p)
        if after != before[p]:
            stale = True
            sys.stdout.writelines(difflib.unified_diff(before[p].splitlines(True), after.splitlines(True), p, p + " (regenerated)"))
    if stale:
        print("generated files are stale: commit the output of make generate", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
