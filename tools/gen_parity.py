#!/usr/bin/env python3
"""Generate docs/PARITY.md, the parity ledger between jlibtorrent (Java) and rlibtorrent (Rust).

Rows come from the jlibtorrent sources: every public type of the hand-written wrapper API
(`com.frostwire.jlibtorrent` and `.alerts`) with each public method, constructor, constant,
nested public enum, and enum constant, plus every SWIG type users can reach (type level).
The status of a row is not guessed: it comes from `tools/parity_status.tsv`, a hand-maintained
table with lines

    KEY <TAB> STATUS <TAB> RUST PATH or REASON

where KEY is `Type`, `Type#member`, `Type.NestedEnum`, `Type.NestedEnum#CONST`, or the wildcard
`Type#*`, and STATUS is `ported`, `n/a` or `todo`. Rows with no entry are `todo`. A few classes
of SWIG plumbing are `n/a` by rule (see SWIG_PLUMBING).

Usage:
    gen_parity.py --jlibtorrent DIR [--out docs/PARITY.md]   regenerate the ledger and README report
    gen_parity.py --check [--require-100] [--jlibtorrent DIR] fail when stale (or below 100%)
    gen_parity.py --summary                                  print the counts of the committed ledger

The generator also writes `docs/parity-rows.tsv`, `docs/parity-tests.tsv`, and updates the
parity badge and report block in `README.md` so `--check` and the tests work without a jlibtorrent checkout.
"""
import argparse
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STATUS_FILE = os.path.join(ROOT, "tools", "parity_status.tsv")
TEST_STATUS_FILE = os.path.join(ROOT, "tools", "parity_tests_status.tsv")
ROWS_FILE = os.path.join(ROOT, "docs", "parity-rows.tsv")
TEST_ROWS_FILE = os.path.join(ROOT, "docs", "parity-tests.tsv")
LEDGER = os.path.join(ROOT, "docs", "PARITY.md")
README_FILE = os.path.join(ROOT, "README.md")
BADGE_START = "<!-- PARITY-BADGE:START -->"
BADGE_END = "<!-- PARITY-BADGE:END -->"
REPORT_START = "<!-- PARITY-REPORT:START -->"
REPORT_END = "<!-- PARITY-REPORT:END -->"
JAVA_SUBDIR = "src/main/java/com/frostwire/jlibtorrent"
JAVA_TEST_SUBDIR = "src/test/java"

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
ENUM_DECL_RE = re.compile(r"public\s+(?:static\s+)?enum\s+(\w+)\s*\{")


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def extract_enum_constants(src, open_brace_end):
    """Extract constant names declared in a Java enum body starting right after `{`."""
    i = open_brace_end
    depth = 0
    buf = []
    while i < len(src):
        ch = src[i]
        if ch == "{":
            depth += 1
        elif ch == "}":
            if depth == 0:
                break
            depth -= 1
        elif ch == ";" and depth == 0:
            break
        if depth == 0:
            buf.append(ch)
        i += 1
    header = "".join(buf)
    clean = []
    pd = 0
    for ch in header:
        if ch == "(":
            pd += 1
        elif ch == ")":
            pd -= 1
        elif pd == 0:
            clean.append(ch)
    out = []
    for raw in "".join(clean).split(","):
        s = re.sub(r"@\w+(?:\([^)]*\))?\s*", "", raw).strip()
        if not s:
            continue
        name = s.split()[0]
        if re.match(r"^[A-Z][A-Z0-9_]*$", name):
            out.append(name)
    return out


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

        top_enum_consts = []
        nested_enums = []
        for em in ENUM_DECL_RE.finditer(src):
            ename = em.group(1)
            consts = extract_enum_constants(src, em.end())
            if ename == tname and kind == "enum":
                top_enum_consts = consts
            else:
                nested_enums.append((ename, consts))

        rows.append(("%s.%s" % (pkg, tname), kind, tname, sorted(set(members)), top_enum_consts, nested_enums))
    return rows


def swig_rows(jdir):
    out = []
    for fn in sorted(os.listdir(jdir)):
        if fn.endswith(".java"):
            out.append(fn[:-5])
    return out


def load_status(path=STATUS_FILE):
    exact, wild = {}, {}
    if not os.path.exists(path):
        return exact, wild
    for line in open(path, encoding="utf-8"):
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


TEST_METHOD_RE = re.compile(
    r"@Test(?:\s*\([^)]*\))?(?:\s+@\w+(?:\s*\([^)]*\))?)*\s+(?:public\s+)?void\s+(\w+)\s*\("
)


def build_test_rows(jroot):
    """Scan all `@Test` methods in jlibtorrent/src/test/java and apply tools/parity_tests_status.tsv."""
    exact, wild = load_status(TEST_STATUS_FILE)
    jtest = os.path.join(jroot, JAVA_TEST_SUBDIR)
    rows = []
    for root, _, files in os.walk(jtest):
        for fn in sorted(files):
            if not fn.endswith(".java"):
                continue
            full = os.path.join(root, fn)
            rel = os.path.relpath(full, jtest).replace(os.sep, "/")
            cls = rel[:-5].replace("/", ".")
            short = cls.removeprefix("com.frostwire.jlibtorrent.")
            src = strip_comments(open(full, encoding="utf-8").read())
            for m in TEST_METHOD_RE.finditer(src):
                method = m.group(1)
                key = "%s#%s" % (short, method)
                st = lookup(key, short, exact, wild) or ("todo", "")
                rows.append((key, rel, st[0], st[1]))
    rows.sort(key=lambda r: (r[0].lower(), r[0]))
    return rows


def reapply_test_status(rows):
    """Re-apply tools/parity_tests_status.tsv onto committed docs/parity-tests.tsv."""
    exact, wild = load_status(TEST_STATUS_FILE)
    fixed = []
    for key, rel, _status, _detail in rows:
        cls = key.split("#", 1)[0]
        st = lookup(key, cls, exact, wild)
        status, detail = st if st is not None else ("todo", "")
        fixed.append((key, rel, status, detail))
    return fixed


def parity_pct_floor(ported, todo):
    """Floored integer percentage `ported / (ported + todo) * 100` (100 iff todo == 0)."""
    denom = ported + todo
    if denom == 0:
        return 100
    if todo == 0:
        return 100
    return min(99, (ported * 100) // denom)


def parity_pct_str(ported, todo):
    """Human-readable percentage string; never prints 100.0% while todo > 0."""
    denom = ported + todo
    if denom == 0 or todo == 0:
        return "100%"
    pct = (ported * 100.0) / denom
    if pct >= 99.95:
        pct = 99.9
    return "%.1f%%" % pct


def parity_badge_color(pct):
    """Shields.io badge color: green at 100%, yellow >= 90%, orange >= 75%, red below."""
    if pct >= 100:
        return "brightgreen"
    if pct >= 90:
        return "yellow"
    if pct >= 75:
        return "orange"
    return "red"


def count_rows(rows, test_rows):
    api = {"ported": 0, "n/a": 0, "todo": 0}
    for r in rows:
        api[r[3]] += 1
    tests = {"ported": 0, "n/a": 0, "todo": 0}
    for r in test_rows:
        tests[r[2]] += 1
    return api, tests


def render_readme_badge(rows, test_rows):
    api, tests = count_rows(rows, test_rows)
    pct = parity_pct_floor(api["ported"] + tests["ported"], api["todo"] + tests["todo"])
    color = parity_badge_color(pct)
    return "[![JLibtorrent parity %d%%](https://img.shields.io/badge/JLibtorrent_parity-%d%%25-%s)](docs/PARITY.md)" % (
        pct,
        pct,
        color,
    )


def render_readme_report(rows, test_rows):
    api, tests = count_rows(rows, test_rows)
    total_ported = api["ported"] + tests["ported"]
    total_na = api["n/a"] + tests["n/a"]
    total_todo = api["todo"] + tests["todo"]
    combined_pct = parity_pct_str(total_ported, total_todo)

    lines = [
        "Parity with [jlibtorrent](https://github.com/frostwire/frostwire-jlibtorrent) is **%s** "
        "(`ported / (ported + todo)`, excluding justified `n/a` items) and enforced by CI (`make parity-check`)."
        % combined_pct,
        "",
        "| Scope | Ported | N/A (justified) | Todo | Total | Parity |",
        "|---|---:|---:|---:|---:|---:|",
        "| API (types, methods, enums, SWIG) | %d | %d | %d | %d | %s |"
        % (
            api["ported"],
            api["n/a"],
            api["todo"],
            len(rows),
            parity_pct_str(api["ported"], api["todo"]),
        ),
        "| Tests (`@Test` -> `#[test]`) | %d | %d | %d | %d | %s |"
        % (
            tests["ported"],
            tests["n/a"],
            tests["todo"],
            len(test_rows),
            parity_pct_str(tests["ported"], tests["todo"]),
        ),
        "| **Combined** | **%d** | **%d** | **%d** | **%d** | **%s** |"
        % (
            total_ported,
            total_na,
            total_todo,
            len(rows) + len(test_rows),
            combined_pct,
        ),
        "",
    ]
    missing = [r[0] for r in rows if r[3] == "todo"] + [r[0] for r in test_rows if r[2] == "todo"]
    if not missing:
        lines.append("Missing (`todo`): none. Full row-by-row ledger in [docs/PARITY.md](docs/PARITY.md).")
    else:
        lines.append("Missing (`todo`): %d item(s) (see [docs/PARITY.md](docs/PARITY.md)):" % len(missing))
        lines.append("")
        for item in missing[:20]:
            lines.append("- `%s`" % item)
        if len(missing) > 20:
            lines.append("- ... and %d more" % (len(missing) - 20))
    return "\n".join(lines)


def replace_block(text, start_marker, end_marker, replacement, inline=False):
    pattern = re.compile(
        re.escape(start_marker) + r".*?" + re.escape(end_marker),
        flags=re.S,
    )
    if not pattern.search(text):
        raise ValueError("README.md is missing %s ... %s markers" % (start_marker, end_marker))
    block = (
        "%s%s%s" % (start_marker, replacement, end_marker)
        if inline
        else "%s\n%s\n%s" % (start_marker, replacement, end_marker)
    )
    return pattern.sub(lambda _: block, text, count=1)


def render_readme(readme_text, rows, test_rows):
    updated = replace_block(
        readme_text, BADGE_START, BADGE_END, render_readme_badge(rows, test_rows), inline=True
    )
    updated = replace_block(updated, REPORT_START, REPORT_END, render_readme_report(rows, test_rows))
    return updated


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


def pascal(const_name):
    return "".join(p.capitalize() for p in const_name.lower().split("_"))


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


def rust_enum_variants():
    """Return {EnumName: (rust_path, set_of_variants)} parsed from rlibtorrent/src."""
    rsrc = os.path.join(ROOT, "rlibtorrent", "src")
    path_prefix = {
        "enums.rs": "rlibtorrent::enums",
        "peer_networks.rs": "rlibtorrent",
        "session.rs": "rlibtorrent",
        "torrent_status.rs": "rlibtorrent",
        "series.rs": "rlibtorrent::series",
    }
    out = {}
    for fn, mod_path in path_prefix.items():
        p = os.path.join(rsrc, fn)
        if not os.path.exists(p):
            continue
        txt = open(p, encoding="utf-8").read()
        for m in re.finditer(r"pub\s+enum\s+(\w+)\s*\{", txt):
            ename = m.group(1)
            i = m.end()
            depth = 0
            buf = []
            while i < len(txt):
                ch = txt[i]
                if ch == "{":
                    depth += 1
                elif ch == "}":
                    if depth == 0:
                        break
                    depth -= 1
                if depth == 0:
                    buf.append(ch)
                i += 1
            vs = set(re.findall(r"^\s+([A-Z][A-Za-z0-9_]*)\b", "".join(buf), flags=re.M))
            out[ename] = ("%s::%s" % (mod_path, ename), vs)
    return out


# Mapping from Java enum key ("MoveFlags", "TorrentStatus.State", ...) -> (RustEnumName, {JAVA_CONST: RustVariant})
ENUM_MAP = {
    "MoveFlags": ("MoveFlags", {}),
    "Operation": ("Operation", {}),
    "PeerNetworks": ("PeerNetworks", {}),
    "PortmapProtocol": ("PortmapProtocol", {}),
    "PortmapTransport": ("PortmapTransport", {}),
    "Priority": (
        "Priority",
        {
            "NORMAL": "Low",
            "TWO": "Priority2",
            "THREE": "Priority3",
            "FOUR": "Normal",
            "FIVE": "Priority5",
            "SIX": "Priority6",
            "SEVEN": "Top",
            "DEFAULT": "Normal",
        },
    ),
    "ProxyType": ("ProxyType", {}),
    "StorageMode": (
        "StorageMode",
        {"STORAGE_MODE_ALLOCATE": "Allocate", "STORAGE_MODE_SPARSE": "Sparse"},
    ),
    "TorrentStats.SeriesMetric": ("SeriesMetric", {}),
    "TorrentStatus.State": ("TorrentState", {}),
    "CloseReason": ("CloseReason", {"NVALID_EXTENDED_MESSAGE": "InvalidExtendedMessage"}),
    "SocketType": ("SocketType", {}),
    "IncomingConnectionAlert.SocketType": (
        "SocketType",
        {
            "SSL_TCP": "TcpSsl",
            "SSL_SOCKS5": "Socks5Ssl",
            "HTTPS": "HttpSsl",
            "SSL_UTP": "UtpSsl",
        },
    ),
}


def enum_const_status(enum_key, const_name, r_enums, a_classes):
    """Resolve a Java enum constant to its exact Rust variant or justified n/a."""
    if enum_key == "AlertType":
        if const_name == "UNKNOWN":
            return ("n/a", "Rust alert::type_name returns Option::None for unknown alert ids instead of an UNKNOWN sentinel")
        low = const_name.lower()
        lt_name = low if low.endswith("_alert") else low + "_alert"
        if lt_name in a_classes:
            return ("ported", 'rlibtorrent::alert::ALERT_TYPES (entry "%s")' % lt_name)
        return None
    if enum_key in ENUM_MAP:
        rust_enum, overrides = ENUM_MAP[enum_key]
        if const_name == "UNKNOWN" and rust_enum in ("StorageMode", "SocketType"):
            return ("n/a", "Rust %s::from_raw returns Option::None for unknown values instead of an UNKNOWN sentinel" % rust_enum)
        if enum_key == "IncomingConnectionAlert.SocketType" and const_name == "NONE":
            return ("n/a", "Rust SocketType::from_raw returns Option::None for raw 0 (no socket)")
        if rust_enum in r_enums:
            rust_path, variants = r_enums[rust_enum]
            cand = overrides.get(const_name, pascal(const_name))
            if cand in variants:
                return ("ported", "%s::%s" % (rust_path, cand))
    return None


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
    cls_fields = fields.get(cls, {})
    for c in (cand, cand + "_message"):
        kind = cls_fields.get(c)
        if kind and kind != "unsupported":
            return ("ported", 'rlibtorrent::Alert::field_int / field_str (member "%s")' % c)
    return None


def build_rows(jroot):
    exact, wild = load_status()
    fields = alert_fields()
    a_classes = alert_classes()
    s_names = setting_names()
    r_enums = rust_enum_variants()
    rows = []
    for jdir, pkg in ((os.path.join(jroot, JAVA_SUBDIR), "wrapper"), (os.path.join(jroot, JAVA_SUBDIR, "alerts"), "wrapper.alerts")):
        for fq, kind, tname, members, top_enum_consts, nested_enums in java_rows(jdir, pkg):
            st = lookup(tname, tname, exact, wild)
            if st is None and pkg == "wrapper.alerts" and (snake(tname) in fields or snake(tname) in a_classes):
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
                    st = settings_status(mem, s_names)
                st = st or ("todo", "")
                rows.append(("%s.%s" % (fq, mem), kind, "member", st[0], st[1]))
            for ec in top_enum_consts:
                key = "%s#%s" % (tname, ec)
                st = exact.get(key) or enum_const_status(tname, ec, r_enums, a_classes)
                if st is None and tname in wild:
                    st = wild[tname]
                if st is None and exact.get(tname, ("", ""))[0] == "n/a":
                    st = ("n/a", exact[tname][1])
                st = st or ("todo", "")
                rows.append(("%s.%s" % (fq, ec), "enum", "const", st[0], st[1]))
            for ne_name, ne_consts in nested_enums:
                ne_key = "%s.%s" % (tname, ne_name)
                ne_fq = "%s.%s" % (fq, ne_name)
                ne_st = exact.get(ne_key)
                if ne_st is None and ne_key in ENUM_MAP and ENUM_MAP[ne_key][0] in r_enums:
                    ne_st = ("ported", r_enums[ENUM_MAP[ne_key][0]][0])
                if ne_st is None and exact.get(tname, ("", ""))[0] == "n/a":
                    ne_st = ("n/a", exact[tname][1])
                ne_st = ne_st or ("todo", "")
                rows.append((ne_fq, "enum", "type", ne_st[0], ne_st[1]))
                for ec in ne_consts:
                    ec_key = "%s#%s" % (ne_key, ec)
                    st = exact.get(ec_key) or enum_const_status(ne_key, ec, r_enums, a_classes)
                    if st is None and ne_key in wild:
                        st = wild[ne_key]
                    if st is None and ne_st[0] == "n/a":
                        st = ("n/a", ne_st[1])
                    st = st or ("todo", "")
                    rows.append(("%s.%s" % (ne_fq, ec), "enum", "const", st[0], st[1]))
    for t in swig_rows(os.path.join(jroot, JAVA_SUBDIR, "swig")):
        st = exact.get("swig." + t)
        if st is None and (t in fields or t in a_classes):
            st = ("ported", "rlibtorrent::Alert (type id from alert::ALERT_TYPES, members as fields)")
        if st is None:
            for rx, why in SWIG_PLUMBING:
                if rx.search(t):
                    st = ("n/a", why)
                    break
        st = st or ("todo", "")
        rows.append(("swig." + t, "swig", "type", st[0], st[1]))
    return rows


def render(rows, test_rows):
    api_counts = {"ported": 0, "n/a": 0, "todo": 0}
    for r in rows:
        api_counts[r[3]] += 1
    test_counts = {"ported": 0, "n/a": 0, "todo": 0}
    for r in test_rows:
        test_counts[r[2]] += 1
    total_ported = api_counts["ported"] + test_counts["ported"]
    total_na = api_counts["n/a"] + test_counts["n/a"]
    total_todo = api_counts["todo"] + test_counts["todo"]

    lines = [
        "# Parity ledger",
        "",
        "Generated by `tools/gen_parity.py` from the jlibtorrent sources; do not edit by hand.",
        "API statuses come from `tools/parity_status.tsv`; test statuses come from `tools/parity_tests_status.tsv`.",
        "Regenerate with `python3 tools/gen_parity.py --jlibtorrent ~/workspace/frostwire-jlibtorrent`.",
        "",
        "How to read it: parity percentage is `ported / (ported + todo)` with `n/a` excluded and",
        "each `n/a` justified. API rows cover every public jlibtorrent class, method, constant, enum,",
        "and enum constant (`wrapper.*`) plus reachable SWIG types (`swig.*`). Test rows cover every",
        "`@Test` method in jlibtorrent's `src/test/java`. `tests/test_parity_ledger.rs` verifies that",
        "every named Rust item and Rust `#[test]` function exists and every `n/a` carries a justification.",
        "",
        "## Summary",
        "",
        "| scope | ported | n/a | todo | total | parity |",
        "|---|---:|---:|---:|---:|---:|",
        "| API | %d | %d | %d | %d | %s |"
        % (
            api_counts["ported"],
            api_counts["n/a"],
            api_counts["todo"],
            len(rows),
            parity_pct_str(api_counts["ported"], api_counts["todo"]),
        ),
        "| Tests | %d | %d | %d | %d | %s |"
        % (
            test_counts["ported"],
            test_counts["n/a"],
            test_counts["todo"],
            len(test_rows),
            parity_pct_str(test_counts["ported"], test_counts["todo"]),
        ),
        "| **Combined** | **%d** | **%d** | **%d** | **%d** | **%s** |"
        % (
            total_ported,
            total_na,
            total_todo,
            len(rows) + len(test_rows),
            parity_pct_str(total_ported, total_todo),
        ),
        "",
        "## API parity",
        "",
        "| status | rows |",
        "|---|---|",
        "| ported | %d |" % api_counts["ported"],
        "| n/a | %d |" % api_counts["n/a"],
        "| todo | %d |" % api_counts["todo"],
        "| total | %d |" % len(rows),
        "",
        "| jlibtorrent | kind | status | rust path or reason |",
        "|---|---|---|---|",
    ]
    for fq, kind, _, status, detail in rows:
        lines.append("| `%s` | %s | %s | %s |" % (fq, kind, status, detail))

    lines.extend([
        "",
        "## Test parity",
        "",
        "| status | tests |",
        "|---|---|",
        "| ported | %d |" % test_counts["ported"],
        "| n/a | %d |" % test_counts["n/a"],
        "| todo | %d |" % test_counts["todo"],
        "| total | %d |" % len(test_rows),
        "",
        "| jlibtorrent test | status | rust test or reason |",
        "|---|---|---|",
    ])
    for key, _, status, detail in test_rows:
        lines.append("| `%s` | %s | %s |" % (key, status, detail))

    return "\n".join(lines) + "\n"


def rows_tsv(rows):
    return "".join("\t".join(r) + "\n" for r in rows)


def summary(path, test_path=TEST_ROWS_FILE):
    api = {"ported": 0, "n/a": 0, "todo": 0}
    for line in open(path, encoding="utf-8"):
        parts = line.rstrip("\n").split("\t")
        api[parts[3]] += 1
    tests = {"ported": 0, "n/a": 0, "todo": 0}
    if os.path.exists(test_path):
        for line in open(test_path, encoding="utf-8"):
            parts = line.rstrip("\n").split("\t")
            tests[parts[2]] += 1
    return {
        "api": api,
        "tests": tests,
        "combined_pct": parity_pct_floor(api["ported"] + tests["ported"], api["todo"] + tests["todo"]),
    }


def reapply_status(rows):
    """Re-apply tools/parity_status.tsv onto committed parity-rows.tsv without Java sources."""
    exact, wild = load_status()
    a_classes = alert_classes()
    r_enums = rust_enum_variants()
    fixed = []
    for fq, kind, level, status, detail in rows:
        if fq.startswith("swig."):
            key, typ = fq, fq
        else:
            parts = fq.split(".")
            tname_idx = next(i for i, p in enumerate(parts) if p[:1].isupper())
            upper_tail = parts[tname_idx:]
            if level == "type":
                typ = ".".join(upper_tail)
                key = typ
            elif len(upper_tail) >= 3 and upper_tail[1][:1].isupper() and kind == "enum":
                typ = "%s.%s" % (upper_tail[0], upper_tail[1])
                key = "%s#%s" % (typ, ".".join(upper_tail[2:]))
            else:
                typ = upper_tail[0]
                key = "%s#%s" % (typ, ".".join(upper_tail[1:]))
        if level == "const":
            const_name = key.split("#", 1)[1]
            st = exact.get(key) or enum_const_status(typ, const_name, r_enums, a_classes)
            if st is None and typ in wild:
                st = wild[typ]
            if st is None and exact.get(typ, ("", ""))[0] == "n/a":
                st = ("n/a", exact[typ][1])
        else:
            st = lookup(key, typ, exact, wild)
            if st is None and level == "member" and "#" in key:
                st = lookup("%s#%s" % (typ, key.split("#")[1].split("(")[0]), typ, exact, wild)
            if st is None and level == "member" and exact.get(typ, ("", ""))[0] == "n/a":
                st = ("n/a", exact[typ][1])
        if st is not None:
            status, detail = st
        fixed.append((fq, kind, level, status, detail))
    return fixed


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--jlibtorrent")
    ap.add_argument("--out", default=LEDGER)
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--require-100", action="store_true")
    ap.add_argument("--summary", action="store_true")
    a = ap.parse_args()
    if a.summary:
        print(summary(ROWS_FILE))
        return 0
    if a.jlibtorrent:
        rows = build_rows(a.jlibtorrent)
        test_rows = build_test_rows(a.jlibtorrent)
    else:
        rows = [tuple(l.rstrip("\n").split("\t")) for l in open(ROWS_FILE, encoding="utf-8")]
        rows = reapply_status(rows)
        test_rows = (
            [tuple(l.rstrip("\n").split("\t")) for l in open(TEST_ROWS_FILE, encoding="utf-8")]
            if os.path.exists(TEST_ROWS_FILE)
            else []
        )
        test_rows = reapply_test_status(test_rows)
    update_readme = os.path.abspath(a.out) == os.path.abspath(LEDGER) and os.path.exists(README_FILE)
    if a.check:
        unjustified_na = (
            [r[0] for r in rows if r[3] == "n/a" and not r[4].strip()]
            + [r[0] for r in test_rows if r[2] == "n/a" and not r[3].strip()]
        )
        if unjustified_na:
            print(
                "unjustified n/a parity row(s): %d (every n/a must carry a reason)" % len(unjustified_na),
                file=sys.stderr,
            )
            for item in unjustified_na[:20]:
                print("  n/a without reason: %s" % item, file=sys.stderr)
            return 1
        stale_targets = []
        if render(rows, test_rows) != open(a.out, encoding="utf-8").read():
            stale_targets.append(a.out)
        if rows_tsv(rows) != open(ROWS_FILE, encoding="utf-8").read():
            stale_targets.append(ROWS_FILE)
        if not os.path.exists(TEST_ROWS_FILE) or rows_tsv(test_rows) != open(TEST_ROWS_FILE, encoding="utf-8").read():
            stale_targets.append(TEST_ROWS_FILE)
        if update_readme:
            readme_cur = open(README_FILE, encoding="utf-8").read()
            try:
                readme_exp = render_readme(readme_cur, rows, test_rows)
            except ValueError as exc:
                print(str(exc), file=sys.stderr)
                return 1
            if readme_exp != readme_cur:
                stale_targets.append(README_FILE)
        if stale_targets:
            print(
                "parity files are stale (%s): run tools/gen_parity.py --jlibtorrent <dir>"
                % ", ".join(os.path.relpath(p, ROOT) for p in stale_targets),
                file=sys.stderr,
            )
            return 1
        if a.require_100:
            if not rows or not test_rows:
                print(
                    "parity ledger is empty: %d API rows, %d test rows" % (len(rows), len(test_rows)),
                    file=sys.stderr,
                )
                return 1
            api_todos = [r[0] for r in rows if r[3] == "todo"]
            test_todos = [r[0] for r in test_rows if r[2] == "todo"]
            if api_todos or test_todos:
                print(
                    "parity is below 100%%: %d API todo, %d test todo" % (len(api_todos), len(test_todos)),
                    file=sys.stderr,
                )
                for item in (api_todos + test_todos)[:20]:
                    print("  todo: %s" % item, file=sys.stderr)
                return 1
        return 0
    os.makedirs(os.path.dirname(a.out), exist_ok=True)
    open(a.out, "w", encoding="utf-8").write(render(rows, test_rows))
    open(ROWS_FILE, "w", encoding="utf-8").write(rows_tsv(rows))
    open(TEST_ROWS_FILE, "w", encoding="utf-8").write(rows_tsv(test_rows))
    if update_readme:
        readme_cur = open(README_FILE, encoding="utf-8").read()
        open(README_FILE, "w", encoding="utf-8").write(render_readme(readme_cur, rows, test_rows))
    api_c, test_c = count_rows(rows, test_rows)
    comb_pct = parity_pct_floor(api_c["ported"] + test_c["ported"], api_c["todo"] + test_c["todo"])
    print(
        "wrote %s: api=%s (%s), tests=%s (%s), combined=%d%%"
        % (
            a.out,
            api_c,
            parity_pct_str(api_c["ported"], api_c["todo"]),
            test_c,
            parity_pct_str(test_c["ported"], test_c["todo"]),
            comb_pct,
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
