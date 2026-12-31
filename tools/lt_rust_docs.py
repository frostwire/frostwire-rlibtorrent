#!/usr/bin/env python3
"""Carry libtorrent's upstream documentation into rlibtorrent's rustdoc.

Documentation text adapted from libtorrent, BSD-3-Clause, (c) Arvid Norberg.

The text comes from docs/lt-docs.json, which jlibtorrent's tools/lt_docs.py exports from libtorrent's
headers (so Javadoc and rustdoc share one extraction): `make lt-docs` refreshes it.

For every struct field, enum variant, method and flag of the safe crate that maps to a libtorrent symbol
this tool appends the upstream text to the item's doc comment, below a marker line
`/// <!-- libtorrent:SYMBOL -->`. The hand written part above the marker is never touched; everything
after the marker is owned by the tool and rewritten by `make lt-rust-docs`. Settings names are written by
tools/gen_settings.py from the same JSON; metric names between the lt-docs markers of stats.rs by this tool.

  tools/lt_rust_docs.py          write the docs
  tools/lt_rust_docs.py --check  exit 1 if the sources differ from what the tool writes
"""
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, "rlibtorrent/src")
JSON = os.path.join(ROOT, "docs/lt-docs.json")
MARK = "<!-- libtorrent:%s -->"
MARK_RE = re.compile(r"<!-- libtorrent:(\S+) -->")

# Rust container -> libtorrent scopes (struct/class/enum names) to look members up in.
SCOPES = {
    "TorrentStatus": ["torrent_status"], "PeerInfo": ["peer_info"], "AddTorrentParams": ["add_torrent_params"],
    "CreateTorrent": ["create_torrent"], "AnnounceEntry": ["announce_entry"], "AnnounceEndpoint": ["announce_endpoint"],
    "AnnounceInfohash": ["announce_infohash"], "InfoHash": ["info_hash_t"], "FileStorage": ["file_storage"],
    "TorrentInfo": ["torrent_info"], "TorrentHandle": ["torrent_handle"], "Session": ["session_handle"],
    "SettingsPack": ["settings_pack"], "BlockInfo": ["block_info"], "PartialPieceInfo": ["partial_piece_info"],
    "DhtLookup": ["dht_lookup"], "DhtRoutingBucket": ["dht_routing_bucket"], "PieceBitfield": ["bitfield"],
    "PeerRequest": ["peer_request"], "FileSlice": ["file_slice"], "PeerClassInfo": ["peer_class_info"],
    "Priority": ["download_priority_t"], "StorageMode": ["storage_mode_t"], "SocketType": ["socket_type_t"],
    "Operation": ["operation_t"], "CloseReason": ["close_reason_t"], "PortmapTransport": ["portmap_transport"],
    "PortmapProtocol": ["portmap_protocol"], "TorrentState": ["state_t"], "MoveFlags": ["move_flags_t"],
    "TorrentFlags": ["torrent_flags"], "AlertCategory": ["alert_category"],
}


def snake(n):
    return re.sub(r"(?<=[a-z0-9])([A-Z])", r"_\1", n).lower()


def md_escape(md):
    """Markdown text from libtorrent as rustdoc-safe: no intra-doc link, HTML tag or bare URL surprises."""
    out = []
    fence = False
    for line in md.expandtabs(4).split("\n"):
        if line.startswith("```"):
            fence = not fence
            out.append(line)
            continue
        if fence:
            out.append(line)
            continue
        parts = re.split(r"(`[^`]*`)", line)
        for i in range(0, len(parts), 2):
            t = parts[i]
            t = t.replace("[", "\\[").replace("]", "\\]").replace("<", "&lt;").replace(">", "&gt;")
            t = re.sub(r"(https?://[^\s)]+)", r"<\1>", t.replace("&lt;", "\x01").replace("&gt;", "\x02"))
            t = t.replace("\x01", "&lt;").replace("\x02", "&gt;")
            parts[i] = t
        out.append("".join(parts))
    return "\n".join(out)


def doc_lines(indent, sym, md):
    pad = " " * indent
    body = md_escape(md).split("\n")
    lines = [pad + "///", pad + "/// " + MARK % sym]
    for l in body:
        lines.append((pad + "/// " + l) if l else pad + "///")
    return lines


def key_candidates(scopes, name):
    return ["%s::%s" % (s, name) for s in scopes]


def process(path, symbols):
    lines = open(path, encoding="utf-8").read().split("\n")
    out = []
    i = 0
    container = None  # (kind, rust_name, indent)
    variant_scope = None
    changed = False

    def lookup(scopes, name):
        for k in key_candidates(scopes, name):
            if k in symbols:
                return k
        return None

    # find every member line first, then patch from the bottom up
    edits = []
    for n, l in enumerate(lines):
        m = re.match(r"^pub (struct|enum) (\w+)", l)
        if m:
            container = (m.group(1), m.group(2), 0)
            variant_scope = None
            continue
        m = re.match(r"^impl(?:<[^>]*>)? (\w+) \{", l)
        if m:
            container = ("impl", m.group(1), 0)
            continue
        m = re.match(r"^\s*(\w+)\((\w+)\) \{\s*$", l)  # flag_type! { Name(inner) {
        if m and "flag_type" not in l:
            container = ("flags", m.group(1), len(l) - len(l.lstrip()))
            continue
        if l.startswith("}") and container and container[0] != "flags":
            container = None
            variant_scope = None
            continue
        if not container:
            continue
        kind, name, _ = container
        scopes = SCOPES.get(name)
        sym = None
        indent = len(l) - len(l.lstrip())
        if kind == "struct" and indent == 4:
            m = re.match(r"^\s+pub (\w+):", l)
            if m and scopes:
                sym = lookup(scopes, m.group(1))
        elif kind == "impl" and indent == 4 and scopes:
            m = re.match(r"^\s+pub (?:const )?(?:unsafe )?fn (\w+)", l)
            if m:
                sym = lookup(scopes, m.group(1))
        elif kind == "flags" and scopes:
            m = re.match(r"^\s+([A-Z][A-Z0-9_]*) = ", l)
            if m and not l.strip().startswith("//"):
                sym = lookup(scopes, m.group(1).lower())
        elif kind == "enum":
            if name == "AlertKind":
                if indent == 4:
                    m = re.match(r"^\s+(\w+)\s*[\{\(,]", l)
                    if m:
                        variant_scope = snake(m.group(1)) + "_alert"
                        sym = variant_scope if variant_scope in symbols else None
                elif indent == 8 and variant_scope:
                    m = re.match(r"^\s+(\w+):", l)
                    if m:
                        sym = lookup([variant_scope], m.group(1))
            elif scopes and indent == 4:
                m = re.match(r"^\s+(\w+)\s*[\{\(,=]", l)
                if m:
                    sym = lookup(scopes, snake(m.group(1)))
        if sym:
            edits.append((n, indent, sym))

    for n, indent, sym in reversed(edits):
        # the doc block above the item, skipping attributes
        j = n - 1
        while j >= 0 and lines[j].strip().startswith("#["):
            j -= 1
        end = j  # last doc line index
        s = end
        while s >= 0 and lines[s].strip().startswith("///"):
            s -= 1
        s += 1
        if s > end:
            continue  # undocumented item: missing_docs reports it, leave it
        # drop an old marker block
        mk = [x for x in range(s, end + 1) if MARK_RE.search(lines[x])]
        if mk:
            s0 = mk[0]
            if s0 > s and lines[s0 - 1].strip() == "///":
                s0 -= 1
            del lines[s0:end + 1]
            end = s0 - 1
        # Rust searches its own bits. The C++ method is an ABI stub that terminates.
        if sym == "bitfield::find_last_clear":
            continue
        new = doc_lines(indent, sym, symbols[sym]["md"])
        lines[end + 1:end + 1] = new
        changed = True
    return "\n".join(lines), edits


# libtorrent describes these six with one shared comment; the text below was checked against
# session_impl.cpp (sent_bytes = payload + protocol, the IP overhead is an MTU 1500 estimate).
METRIC_OVERRIDES = {
    "net.sent_payload_bytes": "Bytes of torrent payload (piece data) sent by the session. Unit: bytes. Included in `net.sent_bytes`.",
    "net.sent_bytes": "Total bytes sent by the session: payload plus BitTorrent protocol messages. Unit: bytes. Does not include the IP header cost, see `net.sent_ip_overhead_bytes`.",
    "net.sent_ip_overhead_bytes": "Estimated IP/TCP/UDP header bytes of everything sent. Unit: bytes. An estimate: libtorrent assumes an MTU of 1500 and adds the header size per packet.",
    "net.recv_payload_bytes": "Bytes of torrent payload (piece data) received by the session. Unit: bytes. Included in `net.recv_bytes`.",
    "net.recv_bytes": "Total bytes received by the session: payload plus BitTorrent protocol messages. Unit: bytes. Does not include the IP header cost, see `net.recv_ip_overhead_bytes`.",
    "net.recv_ip_overhead_bytes": "Estimated IP/TCP/UDP header bytes of everything received. Unit: bytes. Computed like `net.sent_ip_overhead_bytes`.",
}

METRIC_BEGIN = "// BEGIN lt-docs metrics (tools/lt_rust_docs.py)"
METRIC_END = "// END lt-docs metrics"


def metrics_block(symbols):
    """The metric_names! entries of stats.rs, with libtorrent's description and counter/gauge type."""
    names = []
    for k, v in symbols.items():
        if k.startswith("metric:"):
            names.append(k[len("metric:"):])
    # the public constants, keep their names (the safe crate's API)
    used = {
        "dht.dht_nodes": "DHT_NODES_GAUGE_NAME", "disk.file_pool_hits": "FILE_POOL_HITS_COUNTER_NAME",
        "disk.file_pool_misses": "FILE_POOL_MISSES_COUNTER_NAME", "disk.file_pool_race": "FILE_POOL_RACE_COUNTER_NAME",
        "disk.file_pool_size": "FILE_POOL_SIZE_GAUGE_NAME", "disk.file_pool_thread_stall": "FILE_POOL_THREAD_STALL_COUNTER_NAME",
        "net.recv_bytes": "NET_RECV_BYTES_COUNTER_NAME", "net.recv_ip_overhead_bytes": "NET_RECV_IP_OVERHEAD_BYTES_COUNTER_NAME",
        "net.recv_payload_bytes": "NET_RECV_PAYLOAD_BYTES_COUNTER_NAME", "net.sent_bytes": "NET_SENT_BYTES_COUNTER_NAME",
        "net.sent_ip_overhead_bytes": "NET_SENT_IP_OVERHEAD_BYTES_COUNTER_NAME", "net.sent_payload_bytes": "NET_SENT_PAYLOAD_BYTES_COUNTER_NAME",
    }
    out = [METRIC_BEGIN, "metric_names! {"]
    for name, const in sorted(used.items(), key=lambda kv: kv[1]):
        kind = symbols.get("metric:" + name, {}).get("type", "counter")
        out.append("    /// Name of the session statistics metric `%s` (%s)." % (name, "counter: only increases" if kind == "counter" else "gauge: goes up and down"))
        desc = symbols.get("metric:" + name)
        if name in METRIC_OVERRIDES:
            out.append("    ///")
            out.append("    /// " + METRIC_OVERRIDES[name])
        elif desc and desc["md"]:
            out.append("    ///")
            out.append("    /// " + MARK % ("metric:" + name))
            for l in md_escape(desc["md"]).split("\n"):
                out.append(("    /// " + l) if l else "    ///")
        out.append('    %s = "%s",' % (const, name))
    out.append("}")
    out.append(METRIC_END)
    return "\n".join(out)


def main():
    check = "--check" in sys.argv
    symbols = json.load(open(JSON, encoding="utf-8"))["symbols"]
    total = 0
    stale = []
    for dp, dn, fn in os.walk(SRC):
        for f in sorted(fn):
            if not f.endswith(".rs") or f in ("names.rs", "type_ids.rs"):
                continue
            p = os.path.join(dp, f)
            old = open(p, encoding="utf-8").read()
            new, edits = process(p, symbols)
            if f == "stats.rs" and METRIC_BEGIN in new:
                a = new.index(METRIC_BEGIN)
                b = new.index(METRIC_END) + len(METRIC_END)
                new = new[:a] + metrics_block(symbols) + new[b:]
            total += len(edits)
            if new != old:
                stale.append(p)
                if not check:
                    open(p, "w", encoding="utf-8").write(new)
    print("%d documented members, %d file(s) %s" % (total, len(stale), "stale" if check else "rewritten"))
    return 1 if (check and stale) else 0


if __name__ == "__main__":
    sys.exit(main())
