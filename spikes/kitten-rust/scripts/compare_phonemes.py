"""Compares the phonemes Berang's Swift build and this Rust spike make for the same texts.

usage: python3 -I compare_phonemes.py <berang-say> <kitten-rust> <out-dir> <text-source>...

A text source is a bench/sounds/*.tsv (its third column) or bench/corpus.json (every passage sentence). Each text goes
through Berang's own cleanup first, which only the Swift build has (`berang-say site`), so both sides get the same
chunks. Swift's phonemes come from `berang-say sounds`, which prints what it said for every case it fails, so each text
is written as a case that cannot pass. Writes <out-dir>/prepared.json, swift.json, rust.json and diff.txt.
"""
import json
import os
import re
import subprocess
import sys
import tempfile


def texts(path):
    if path.endswith(".json"):
        corpus = json.load(open(path))
        return [s for p in corpus["passages"] for s in p["sentences"]]
    rows = open(path, encoding="utf-8").read().split("\n")[1:]
    return [r.split("\t")[2] for r in rows if r]


def main(say, rust, out, sources):
    os.makedirs(out, exist_ok=True)
    seen = []
    for s in sources:
        for t in texts(s):
            if t not in seen:
                seen.append(t)

    prepared = {}
    cwd = os.path.dirname(os.path.abspath(say))
    for t in seen:
        with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False, encoding="utf-8") as f:
            f.write(t)
        run = subprocess.run([os.path.abspath(say), "site", f.name], cwd=cwd, capture_output=True, text=True, check=True)
        os.unlink(f.name)
        prepared[t] = [re.sub(r"^\[\d+:\d+\] ", "", line) for line in run.stdout.split("\n") if line]
    json.dump(prepared, open(f"{out}/prepared.json", "w"), ensure_ascii=False, indent=1)

    with tempfile.NamedTemporaryFile("w", suffix=".tsv", delete=False, encoding="utf-8") as f:
        f.write("word\tsound\ttext\tsource\n")
        for t in seen:
            f.write(f"x\tZZZ\t{t}\tprobe\n")
    run = subprocess.run([os.path.abspath(say), "sounds", f.name], cwd=cwd, capture_output=True, text=True, check=True)
    os.unlink(f.name)
    swift, lines = {}, run.stdout.split("\n")
    for i, line in enumerate(lines):
        if line.startswith("WRONG x: want ZZZ"):
            swift[lines[i + 1].strip()] = lines[i + 2].strip()
    missing = [t for t in seen if t not in swift]
    if missing:
        sys.exit(f"Swift gave no phonemes for {len(missing)} texts, such as {missing[0]!r}")
    json.dump(swift, open(f"{out}/swift.json", "w"), ensure_ascii=False, indent=1)

    run = subprocess.run([rust, "phonemes-of", f"{out}/prepared.json"], capture_output=True, text=True, check=True)
    mine = json.loads(run.stdout)
    json.dump(mine, open(f"{out}/rust.json", "w"), ensure_ascii=False, indent=1)

    report = []
    for src in sources:
        ts = texts(src)
        same = sum(1 for t in ts if swift[t] == mine[t])
        report.append(f"{os.path.basename(src)}: {same} of {len(ts)} identical")
        for t in ts:
            if swift[t] != mine[t]:
                report.append(f"  text:  {t}\n  swift: {swift[t]}\n  rust:  {mine[t]}")
    open(f"{out}/diff.txt", "w").write("\n".join(report) + "\n")
    print("\n".join(report))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:])
