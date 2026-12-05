#!/usr/bin/env python3
"""Fail unless every public item of the crate has documentation.

Reads the JSON that `cargo +nightly rustdoc -- -Z unstable-options --show-coverage --output-format json` writes
(target/doc/rlibtorrent.json) and prints the totals. The crate also denies `missing_docs` at compile time on
stable; this gate additionally counts items rustc's lint does not (for example re-exports and trait impl
items documented through their trait) and keeps the number at 100%, the way docs.frostwire.com reports it.

Usage: doc_coverage.py path/to/rlibtorrent.json [--min PERCENT]
"""
import argparse
import json
import sys


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("report")
    ap.add_argument("--min", type=float, default=100.0)
    args = ap.parse_args()
    with open(args.report, encoding="utf-8") as f:
        files = json.load(f)
    total = sum(v["total"] for v in files.values())
    documented = sum(v["with_docs"] for v in files.values())
    percent = 100.0 * documented / total if total else 100.0
    print(f"documented {documented} of {total} public items ({percent:.1f}%)")
    missing = [(name, v["total"] - v["with_docs"]) for name, v in files.items() if v["with_docs"] < v["total"]]
    for name, n in sorted(missing):
        print(f"  {n} undocumented in {name}")
    if percent < args.min:
        print(f"documentation coverage is below {args.min}%", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
