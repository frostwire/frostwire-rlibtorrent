"""Helpers shared by the generators that read libtorrent headers."""
import re

ABI = 100  # rlibtorrent builds with deprecated-functions off, which libtorrent maps to this ABI version


def active_lines(text):
    """Yield the lines that are compiled when TORRENT_ABI_VERSION == ABI (nested #if/#else/#endif tracked)."""
    stack = []  # one entry per open #if: (this branch active, parent active)
    live = True
    for line in text.splitlines():
        m = re.match(r"\s*#\s*(if|ifdef|ifndef|else|endif|elif)\b(.*)", line)
        if not m:
            if live:
                yield line
            continue
        kind, rest = m.group(1), m.group(2)
        if kind in ("if", "ifdef", "ifndef"):
            cond = True
            abi = re.match(r"\s*TORRENT_ABI_VERSION\s*(==|<=|<|>=|>|!=)\s*(\d+)", rest)
            if abi:
                cond = eval("%d %s %s" % (ABI, abi.group(1), abi.group(2)))
            stack.append((cond, live))
            live = live and cond
        elif kind == "else":
            cond, parent = stack[-1]
            stack[-1] = (not cond, parent)
            live = parent and not cond
        elif kind == "elif":
            cond, parent = stack[-1]
            stack[-1] = (False, parent)
            live = False
        elif kind == "endif":
            _, parent = stack.pop()
            live = parent


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)
