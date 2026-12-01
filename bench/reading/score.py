"""Scores what Berang reads from each saved page: whether it reads in page order, and the checks in checks.tsv.

usage: python3 -I bench/reading/score.py BERANG_GRAB [PAGE ...]   (default: every saved page that has a tree)

Page order comes from the saved accessibility tree itself, the order its text sits in, not from Berang's reader.
A block that comes before text it follows on the page is out of order. Blocks too short to place, or whose text
the tree doesn't hold, are left out of the order count.
"""
import json
import lzma
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
PAGES = os.path.join(HERE, "../../mac/Tests/TextGrabTests/Pages")
# Shorter text, like "History" or "•", turns up in too many places to place.
SHORTEST = 12


def squash(s):
    return "".join(c for c in s.lower() if c.isalnum())


def page_text(node):
    """The tree's text in document order."""
    out = []
    stack = [node]
    while stack:
        n = stack.pop()
        if n.get("r") in ("AXStaticText", "AXTextArea") and n.get("v"):
            out.append(n["v"])
        stack.extend(reversed(n.get("c", [])))
    return squash("".join(out))


def read(grab, name):
    md = subprocess.run([grab, "--replay", os.path.join(PAGES, f"{name}.json.lzma")],
                        capture_output=True, text=True, check=True).stdout
    return [b for b in md.split("\n\n") if b.strip()]


def out_of_order(blocks, text):
    """The blocks that come before text they follow on the page, and how many blocks could be placed."""
    late, placed, at = [], 0, 0
    for b in blocks:
        key = squash(b.removeprefix("# "))
        if len(key) < SHORTEST or key not in text:
            continue
        placed += 1
        found = text.find(key, at)
        if found < 0:
            late.append(b)
        else:
            at = found + len(key)
    return late, placed


def checks():
    """page -> [(kind, text, next)]. Each check matches blocks by how they start:
    heading: a heading block is `text`. read: a block starts with `text`. skip: no block does.
    follows: the block right after the one that starts with `text` starts with `next`."""
    out = {}
    with open(os.path.join(HERE, "checks.tsv"), encoding="utf-8") as f:
        for line in f.read().splitlines()[1:]:
            page, kind, text, nxt = line.split("\t")
            assert kind in ("heading", "read", "skip", "follows") and bool(nxt) == (kind == "follows"), line
            out.setdefault(page, []).append((kind, text, nxt))
    return out


def passes(kind, text, nxt, blocks):
    starts = [b.startswith(text) for b in blocks]
    if kind == "heading":
        return f"# {text}" in blocks
    if kind == "follows":
        return any(s and i + 1 < len(blocks) and blocks[i + 1].startswith(nxt) for i, s in enumerate(starts))
    return any(starts) == (kind == "read")


def main():
    grab = sys.argv[1]
    with open(os.path.join(PAGES, "pages.tsv"), encoding="utf-8") as f:
        rows = [line.split("\t") for line in f.read().splitlines()[1:]]
    names = sys.argv[2:] or [r[0] for r in rows if r[1] != "pdf"]
    want = checks()
    if not sys.argv[2:]:
        unknown = set(want) - set(names)
        assert not unknown, f"checks.tsv names pages that aren't saved: {unknown}"
    total = {"placed": 0, "late": 0, "checks": 0, "failed": 0}
    print(f"{'page':32} {'blocks':>6} {'placed':>6} {'out of order':>12} {'checks':>7}")
    failures = []
    for name in names:
        with open(os.path.join(PAGES, f"{name}.json.lzma"), "rb") as f:
            tree = json.loads(lzma.decompress(f.read()))
        blocks = read(grab, name)
        late, placed = out_of_order(blocks, page_text(tree))
        failed = [(k, t, x) for k, t, x in want.get(name, []) if not passes(k, t, x, blocks)]
        n = len(want.get(name, []))
        print(f"{name:32} {len(blocks):6} {placed:6} {len(late):12} {n - len(failed):3}/{n:<3}")
        failures += [f"{name}: out of order: {b[:90]}" for b in late]
        failures += [f"{name}: {k} failed: {t}" + (f" >> {x}" if x else "") for k, t, x in failed]
        total["placed"] += placed
        total["late"] += len(late)
        total["checks"] += n
        total["failed"] += len(failed)
    print()
    print(f"in page order: {total['placed'] - total['late']} of {total['placed']} placed blocks")
    print(f"checks passed: {total['checks'] - total['failed']} of {total['checks']}")
    if failures:
        print()
        print("\n".join(failures))


if __name__ == "__main__":
    main()
