"""The phonemes Kitten's own training frontend (Python Misaki with the spaCy tagger, CMUdict, and the BART) makes for the
chunks in <cmp-dir>/prepared.json, with its text normalisation off because Berang cleans the text itself.

usage: <kittenml venv>/bin/python -I reference_phonemes.py <kittenml-site-packages> <model-snapshot> <cmp-dir>
Writes <cmp-dir>/ref.json.
"""
import json
import sys

site, snapshot, out = sys.argv[1:4]
sys.path.insert(0, site)
from kittenml.kittentts2_tiny.frontend import Frontend

frontend = Frontend("v1", json.load(open(f"{snapshot}/vocab.json")), f"{snapshot}/g2p")
g2p = frontend.g2p("en")
prepared = json.load(open(f"{out}/prepared.json"))
ref = {t: " ".join(g2p(c, normalise=False).phonemes for c in chunks) for t, chunks in prepared.items()}
json.dump(ref, open(f"{out}/ref.json", "w"), ensure_ascii=False, indent=1)
print(len(ref), "texts")
