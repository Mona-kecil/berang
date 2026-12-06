"""Counts how often Swift's and Rust's phonemes equal the Kitten training frontend's (Python Misaki, spaCy tagger).

usage: python3 -I three_way.py <cmp-dir> <bench-dir> [-v]
<cmp-dir> holds swift.json, rust.json and ref.json from compare_phonemes.py and reference_phonemes.py.
"""
import json
import sys

d, bench = sys.argv[1], sys.argv[2]
swift, rust, ref = (json.load(open(f"{d}/{n}.json")) for n in ("swift", "rust", "ref"))
sets = {"corpus": [s for p in json.load(open(f"{bench}/corpus.json"))["passages"] for s in p["sentences"]]}
for f in ("cases", "held-out", "fresh"):
    sets[f] = [r.split("\t")[2] for r in open(f"{bench}/sounds/{f}.tsv", encoding="utf-8").read().split("\n")[1:] if r]
print("file: texts, swift==ref, rust==ref, swift==rust")
for name, texts in sets.items():
    n = lambda a, b: sum(a[t] == b[t] for t in texts)
    print(f"{name}: {len(texts)}, {n(swift, ref)}, {n(rust, ref)}, {n(swift, rust)}")
if "-v" in sys.argv:
    for t in sets["corpus"]:
        if swift[t] != rust[t]:
            print(f"text:  {t}\n swift: {swift[t]}\n rust:  {rust[t]}\n ref:   {ref[t]}")
