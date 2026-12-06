"""Median and range of the metrics bench.sh collected.

usage: summarize_bench.py <out-dir> <rounds>
"""
import json
import statistics
import sys

out, rounds = sys.argv[1], int(sys.argv[2])


def passage(side, i, pid):
    m = json.load(open(f"{out}/{side}-{i}/metrics.json"))
    return next(p for p in m["passages"] if p["id"] == pid)


def span(values, unit=""):
    return f"{statistics.median(values):.3f}{unit} (range {min(values):.3f} to {max(values):.3f})"


rows = []
for side in ("rust", "python"):
    first = [passage(side, i, "para")["first_audio_s"] for i in range(1, rounds + 1)]
    # Python's audio has no pause after its last sentence, and Rust's has one after every sentence, as Berang plays it.
    # Work per second of speech leaves the pauses out of both.
    rtf = [passage(side, i, "long")["rtf_speech" if side == "rust" else "rtf"] for i in range(1, rounds + 1)]
    rows.append((side, first, rtf))
    extra = ""
    if side == "rust":
        longs = [passage(side, i, "long") for i in range(1, rounds + 1)]
        extra = (
            f"; long: model {span([p['model_s'] / p['speech_s'] for p in longs])} s per s of speech, "
            f"phonemes {span([p['phonemes_s'] / p['speech_s'] for p in longs])}, "
            f"with pauses counted {span([p['rtf'] for p in longs])}, "
            f"stall {max(p['stall_s'] for p in longs):.3f} s, empty sentences {sum(p['empty_sentences'] for p in longs)}"
        )
    print(f"{side}: first audio of para {span(first, ' s')}; work per second of speech on long {span(rtf)}{extra}")
print("runs:", rounds, "each")
