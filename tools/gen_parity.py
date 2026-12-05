#!/usr/bin/env python3
"""Generate docs/PARITY.md, the parity ledger between jlibtorrent (Java) and rlibtorrent (Rust).

Rows come from the jlibtorrent sources: every public type of the hand-written wrapper API
(`com.frostwire.jlibtorrent` and `.alerts`) with each public method, constructor and constant, and every
SWIG type users can reach (type level). The status of a row is not guessed: it comes from
`tools/parity_status.tsv`, a hand-maintained table with lines

    KEY <TAB> STATUS <TAB> RUST PATH or REASON

where KEY is `Type`, `Type#member` or the wildcard `Type#*`, and STATUS is `ported`, `n/a` or `todo`.
Rows with no entry are `todo`. A few classes of SWIG plumbing are `n/a` by rule (see SWIG_PLUMBING).

Usage:
    gen_parity.py --jlibtorrent DIR [--out docs/PARITY.md]   regenerate the ledger
    gen_parity.py --check [--jlibtorrent DIR]                fail when the ledger is stale
    gen_parity.py --summary                                  print the counts of the committed ledger

The generator also writes `docs/parity-rows.tsv` (the machine-readable rows) so `--check` and the tests
work without a jlibtorrent checkout.
"""
import argparse
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STATUS_FILE = os.path.join(ROOT, "tools", "parity_status.tsv")
ROWS_FILE = os.path.join(ROOT, "docs", "parity-rows.tsv")
LEDGER = os.path.join(ROOT, "docs", "PARITY.md")
JAVA_SUBDIR = "src/main/java/com/frostwire/jlibtorrent"

SWIG_PLUMBING = [
    (re.compile(r"^SWIGTYPE_"), "SWIG pointer type placeholder"),
    (re.compile(r"_vector(_vector)?$|_vector_pair$"), "SWIG std::vector wrapper; Rust uses Vec"),
    (re.compile(r"_pair$|_map$|_pair_vector$"), "SWIG std::pair/map wrapper; Rust uses tuples and maps"),
    (re.compile(r"^(libtorrent_jni|libtorrentConstants|OwnedPointer|posix_wrapper|posix_stat_t)$"), "SWIG/JNI plumbing"),
    (re.compile(r"_listener$|_callback$"), "Java callback interface; Rust uses closures"),
    (re.compile(r"^(byte_span|byte_const_span|string_view|byte_array_32|byte_array_64|bitset_96|bitset_128)$"), "C++ span/view type; Rust uses slices and arrays"),
    (re.compile(r"^(client_data_t|session_proxy)$"), "C++ implementation detail not reachable as a Rust concept"),
]

TYPE_RE = re.compile(r"^public\s+(?:abstract\s+|final\s+|static\s+)*(class|interface|enum)\s+(\w+)")
MEMBER_RE = re.compile(
    r"^    public\s+(?:static\s+|final\s+|abstract\s+|synchronized\s+|default\s+)*"
    r"(?:<[^>]+>\s+)?(?P<ret>[\w.<>\[\], ?]+?\s+)?(?P<name>\w+)\s*\((?P<args>[^)]*)"
)
CONST_RE = re.compile(r"^    public\s+static\s+final\s+[\w.<>\[\]]+\s+(\w+)\s*=")


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def java_rows(jdir, pkg):
    rows = []
    for fn in sorted(os.listdir(jdir)):
        if not fn.endswith(".java"):
            continue
        src = strip_comments(open(os.path.join(jdir, fn), encoding="utf-8").read())
        tname, kind = None, None
        members = []
        for line in src.splitlines():
            m = TYPE_RE.match(line)
            if m and tname is None:
                kind, tname = m.group(1), m.group(2)
                continue
            if tname is None:
                continue
            c = CONST_RE.match(line)
            if c:
                members.append(c.group(1))
                continue
            m = MEMBER_RE.match(line)
            if m and m.group("name") not in ("if", "for", "while", "switch", "return", "new"):
                name = m.group("name")
                argtypes = ",".join(
                    a.strip().rsplit(" ", 1)[0].strip() for a in m.group("args").split(",") if a.strip()
                )
                members.append("%s(%s)" % (name, argtypes))
        if tname is None:
            continue
        rows.append(("%s.%s" % (pkg, tname), kind, tname, sorted(set(members))))
    return rows


def swig_rows(jdir):
    out = []
    for fn in sorted(os.listdir(jdir)):
        if fn.endswith(".java"):
            out.append(fn[:-5])
    return out


def load_status():
    exact, wild = {}, {}
    if not os.path.exists(STATUS_FILE):
        return exact, wild
    for line in open(STATUS_FILE, encoding="utf-8"):
        line = line.rstrip("\n")
        if not line or line.startswith("#"):
            continue
        parts = line.split("\t")
        key, status = parts[0], parts[1]
        detail = parts[2] if len(parts) > 2 else ""
        if status not in ("ported", "n/a", "todo"):
            sys.exit("bad status %r for %s" % (status, key))
        (wild if key.endswith("#*") else exact)[key[:-2] if key.endswith("#*") else key] = (status, detail)
    return exact, wild


def lookup(key, typ, exact, wild):
    if key in exact:
        return exact[key]
    if "#" in key and typ in wild:
        return wild[typ]
    return None


ALERT_FIELDS = os.path.join(ROOT, "docs", "alert-fields.tsv")
ALERT_TYPE_IDS = os.path.join(ROOT, "rlibtorrent", "src", "alert", "type_ids.rs")


def alert_classes():
    """Names of every alert class libtorrent defines at the pinned revision (generated type_ids.rs)."""
    if not os.path.exists(ALERT_TYPE_IDS):
        return set()
    return set(re.findall(r'\(\d+, "(\w+)"\)', open(ALERT_TYPE_IDS, encoding="utf-8").read()))


ALERT_COMMON = {
    "handle": "rlibtorrent::Alert::torrent",
    "message": "rlibtorrent::Alert::message",
    "timestamp": "rlibtorrent::Alert::timestamp_ms",
    "category": "rlibtorrent::Alert::category",
    "type": "rlibtorrent::Alert::type_id",
    "torrentHandle": "rlibtorrent::Alert::torrent",
    "what": "rlibtorrent::Alert::type_name",
}


def snake(name):
    return re.sub(r"(?<=[a-z0-9])([A-Z])", r"_\1", name).lower()


def alert_fields():
    """alert class -> {field: kind}, from docs/alert-fields.tsv (written by gen_alert_fields.py)."""
    out = {}
    if os.path.exists(ALERT_FIELDS):
        for line in open(ALERT_FIELDS, encoding="utf-8"):
            parts = line.rstrip("\n").split("\t")
            if len(parts) == 3:
                out.setdefault(parts[0], {})[parts[1]] = parts[2]
    return out


SETTING_NAMES = os.path.join(ROOT, "rlibtorrent", "src", "settings", "names.rs")


def setting_names():
    """setting name -> group (strings/ints/bools), from the generated names.rs."""
    out, group = {}, None
    if os.path.exists(SETTING_NAMES):
        for line in open(SETTING_NAMES, encoding="utf-8"):
            m = re.match(r"pub mod (\w+) \{", line)
            if m:
                group = m.group(1)
            m = re.match(r'\s+pub const (\w+): &str = "(\w+)";', line)
            if m and group:
                out[m.group(2)] = group
    return out


def settings_status(member, names):
    """Java SettingsPack getters/setters named after a libtorrent setting map to the typed constants."""
    base = member.split("(")[0]
    stem = re.sub(r"^(get|set|is)(?=[A-Z])", "", base)
    for cand in (snake(stem), snake(stem[0].lower() + stem[1:])):
        if cand in names:
            g = names[cand]
            acc = {"strings": "set_str / get_str", "ints": "set_int / get_int", "bools": "set_bool / get_bool"}[g]
            return ("ported", "rlibtorrent::SettingsPack::%s with settings::%s::%s" % (acc.split(" / ")[0], g, cand.upper()))
    return None


def alert_status(tname, member, fields):
    """Status of a Java alert getter derived from the generic alert fields, or None."""
    cls = snake(tname)
    base = member.split("(")[0]
    if base == tname:
        return ("n/a", "SWIG wrapper plumbing: Rust alerts are built by the shim, not constructed from a native alert")
    if base == "swig":
        return ("n/a", "SWIG wrapper plumbing: Rust owns the native object directly")
    if cls not in fields and cls not in alert_classes():
        return None
    if base == "operation":
        return ("ported", 'rlibtorrent::Alert::field_int (member "op", mapped with enums::Operation::from_raw)')
    if base in ALERT_COMMON:
        return ("ported", ALERT_COMMON[base])
    cand = snake(base[3:] if base.startswith("get") and len(base) > 3 else base)
    for c in (cand, cand + "_message"):
        kind = fields[cls].get(c)
        if kind and kind != "unsupported":
            return ("ported", 'rlibtorrent::Alert::field_int / field_str (member "%s")' % c)
    return None


def build_rows(jroot):
    exact, wild = load_status()
    fields = alert_fields()
    rows = []
    for jdir, pkg in ((os.path.join(jroot, JAVA_SUBDIR), "wrapper"), (os.path.join(jroot, JAVA_SUBDIR, "alerts"), "wrapper.alerts")):
        for fq, kind, tname, members in java_rows(jdir, pkg):
            st = lookup(tname, tname, exact, wild)
            if st is None and pkg == "wrapper.alerts" and (snake(tname) in fields or snake(tname) in alert_classes()):
                st = ("ported", "rlibtorrent::Alert (type id from alert::ALERT_TYPES, members as fields)")
            st = st or ("todo", "")
            rows.append((fq, kind, "type", st[0], st[1]))
            for mem in members:
                key = "%s#%s" % (tname, mem)
                name_only = "%s#%s" % (tname, mem.split("(")[0])
                st = lookup(key, tname, exact, wild) or lookup(name_only, tname, exact, wild)
                if st is None and wild.get(tname) is None and exact.get(tname, ("", ""))[0] == "n/a":
                    st = ("n/a", exact[tname][1])
                if st is None and pkg == "wrapper.alerts":
                    st = alert_status(tname, mem, fields)
                if st is None and tname == "SettingsPack":
                    st = settings_status(mem, setting_names())
                st = st or ("todo", "")
                rows.append(("%s.%s" % (fq, mem), kind, "member", st[0], st[1]))
    fields = alert_fields()
    for t in swig_rows(os.path.join(jroot, JAVA_SUBDIR, "swig")):
        st = exact.get("swig." + t)
        if st is None and (t in fields or t in alert_classes()):
            st = ("ported", "rlibtorrent::Alert (type id from alert::ALERT_TYPES, members as fields)")
        if st is None:
            for rx, why in SWIG_PLUMBING:
                if rx.search(t):
                    st = ("n/a", why)
                    break
        st = st or ("todo", "")
        rows.append(("swig." + t, "swig", "type", st[0], st[1]))
    return rows


def render(rows):
    counts = {"ported": 0, "n/a": 0, "todo": 0}
    for r in rows:
        counts[r[3]] += 1
    lines = [
        "# Parity ledger",
        "",
        "Generated by `tools/gen_parity.py` from the jlibtorrent sources; do not edit by hand.",
        "Statuses come from `tools/parity_status.tsv`. Regenerate with",
        "`python3 tools/gen_parity.py --jlibtorrent ~/workspace/frostwire-jlibtorrent`.",
        "",
        "How to read it: each row is a public jlibtorrent class or member (`wrapper.*`, the hand-written API)",
        "or a SWIG type users can reach (`swig.*`). `ported` names the Rust item that mirrors it (method names",
        "are the snake_case of the Java camelCase; getter/setter pairs become `x()` and `set_x()`).",
        "`n/a` is a deliberate difference with its reason (Java plumbing such as `swig()` or `close()`, which",
        "Rust's ownership replaces). `todo` is MISSING: not mirrored yet, with the reason in the status",
        "table; a ledger with no `todo` rows has full parity of the public high-level API. A test",
        "(`tests/test_parity_ledger.rs`) checks that every Rust item named here exists.",
        "",
        "| status | rows |",
        "|---|---|",
        "| ported | %d |" % counts["ported"],
        "| n/a | %d |" % counts["n/a"],
        "| todo | %d |" % counts["todo"],
        "| total | %d |" % len(rows),
        "",
        "Rows: wrapper API types and members (`wrapper.*`), and SWIG types users reach (`swig.*`, type level).",
        "",
        "| jlibtorrent | kind | status | rust path or reason |",
        "|---|---|---|---|",
    ]
    for fq, kind, _, status, detail in rows:
        lines.append("| `%s` | %s | %s | %s |" % (fq, kind, status, detail))
    return "\n".join(lines) + "\n"


def rows_tsv(rows):
    return "".join("\t".join(r) + "\n" for r in rows)


def summary(path):
    counts = {"ported": 0, "n/a": 0, "todo": 0}
    for line in open(path, encoding="utf-8"):
        parts = line.rstrip("\n").split("\t")
        counts[parts[3]] += 1
    return counts


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--jlibtorrent")
    ap.add_argument("--out", default=LEDGER)
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--summary", action="store_true")
    a = ap.parse_args()
    if a.summary:
        print(summary(ROWS_FILE))
        return 0
    if a.jlibtorrent:
        rows = build_rows(a.jlibtorrent)
    else:
        rows = [tuple(l.rstrip("\n").split("\t")) for l in open(ROWS_FILE, encoding="utf-8")]
        # Re-apply the status table on the stored rows, so edits to it are checked without Java sources.
        exact, wild = load_status()
        fixed = []
        for fq, kind, level, status, detail in rows:
            if fq.startswith("swig."):
                key, typ = fq, fq
            else:
                head, _, mem = fq.partition("#")
                parts = fq.split(".")
                tname_idx = next(i for i, p in enumerate(parts) if p[:1].isupper())
                typ = parts[tname_idx]
                key = typ if level == "type" else "%s#%s" % (typ, ".".join(parts[tname_idx + 1:]))
            st = lookup(key, typ, exact, wild)
            if st is None and level == "member":
                st = lookup("%s#%s" % (typ, key.split("#")[1].split("(")[0]), typ, exact, wild)
            if st is None and level == "member" and exact.get(typ, ("", ""))[0] == "n/a":
                st = ("n/a", exact[typ][1])
            if st is not None:
                status, detail = st
            fixed.append((fq, kind, level, status, detail))
        rows = fixed
    if a.check:
        if render(rows) != open(a.out, encoding="utf-8").read() or rows_tsv(rows) != open(ROWS_FILE, encoding="utf-8").read():
            print("docs/PARITY.md is stale: run tools/gen_parity.py --jlibtorrent <dir>", file=sys.stderr)
            return 1
        return 0
    os.makedirs(os.path.dirname(a.out), exist_ok=True)
    open(a.out, "w", encoding="utf-8").write(render(rows))
    open(ROWS_FILE, "w", encoding="utf-8").write(rows_tsv(rows))
    print("wrote %s: %s" % (a.out, {s: sum(1 for r in rows if r[3] == s) for s in ("ported", "n/a", "todo")}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
