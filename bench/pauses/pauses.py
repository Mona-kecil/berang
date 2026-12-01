# /// script
# requires-python = "==3.12.*"
# dependencies = ["torch==2.5.1", "torchaudio==2.5.1"]
# ///
"""Scores the pauses Berang's voices leave at the word boundaries listed in cases.json.

python3 bench/pauses/pauses.py text FILE    Writes the cases' text to FILE, one paragraph per case.
uv run bench/pauses/pauses.py score DIR...  DIR is a `berang-say synth` folder; its name is the engine's.
                                            Writes DIR/pauses.json and prints each boundary and a summary.

A boundary is a pair of spoken words, such as "per" and "project". The words are found in the text Berang
sends to the voice, with its chunks played one after the other, so a pause at a sentence end counts the end of one
chunk and the start of the next. Where each word begins comes from forced alignment (wav2vec2, as bench/timing
does). The pause is the longest run of quiet 10 ms frames between the two words' sounds.
"""
import json
import os
import re
import sys
import wave as wavfile

HERE = os.path.dirname(os.path.abspath(__file__))
FRAME = 0.010  # seconds per energy frame
QUIET = 30  # dB below the paragraph's loud frames (their 95th percentile) at which a frame counts as quiet
# Under SHORT ms is "none" (words that run together), SHORT up to LONG ms is "comma", LONG ms and over is "long"
# (a sentence end). They come from measured audio; see "Thresholds" in README.md.
SHORT, LONG = 120, 500


def cases():
    return json.load(open(os.path.join(HERE, "cases.json"), encoding="utf-8"))["cases"]


def classify(ms):
    return "none" if ms < SHORT else "comma" if ms < LONG else "long"


def passes(expected, ms):
    """A joined word has no pause and a sentence end has a long one. A comma may go unpaused, as Kitten's sometimes
    does, but is never a sentence end."""
    return ms is not None and (ms < SHORT if expected == "none" else ms < LONG if expected == "comma" else ms >= LONG)


def tokens(text):
    """The spoken words of a chunk: a hyphen or dash joins nothing, and a token needs a letter."""
    return [w for w in (re.sub(r"[^a-z']", "", t.lower()) for t in re.split(r"[\s\-–—]+", text)) if w]


def align(dirs):
    import torch
    import torchaudio

    bundle = torchaudio.pipelines.WAV2VEC2_ASR_BASE_960H
    model = bundle.get_model().eval()
    index = {c: i for i, c in enumerate(bundle.get_labels())}
    for d in dirs:
        paragraphs = {}  # case -> [(word, first letter's start, last letter's start) in seconds, ...], samples
        for entry in json.load(open(os.path.join(d, "manifest.json"))):
            p = int(re.match(r"p(\d+)c", entry["wav"]).group(1))
            with wavfile.open(os.path.join(d, entry["wav"])) as f:
                rate = f.getframerate()
                pcm = torch.frombuffer(bytearray(f.readframes(f.getnframes())), dtype=torch.int16)
            wave = (pcm.float() / 32767).unsqueeze(0)
            heard = torchaudio.functional.resample(wave, rate, bundle.sample_rate)
            with torch.inference_mode():
                emission, _ = model(heard)
            words = tokens(entry["text"])
            ids = [index[c] for w in words for c in w.upper()]
            aligned, _ = torchaudio.functional.forced_align(torch.log_softmax(emission, dim=-1), torch.tensor([ids]), blank=0)
            spans = torchaudio.functional.merge_tokens(aligned[0], torch.zeros(len(aligned[0])))
            seconds = heard.shape[1] / bundle.sample_rate / emission.shape[1]
            words_at, at = [], 0
            para = paragraphs.setdefault(p, {"words": [], "samples": []})
            offset = sum(len(s) for s in para["samples"]) / rate
            for w in words:
                words_at.append((w, offset + spans[at].start * seconds, offset + spans[at + len(w) - 1].start * seconds))
                at += len(w)
            para["words"] += words_at
            para["samples"].append(wave[0])
            para["rate"] = rate
        yield d, paragraphs


def longest_quiet(samples, rate, a, b):
    """The longest run, in ms, of quiet frames between seconds a and b."""
    import torch

    n = int(FRAME * rate)
    energy = 10 * torch.log10(samples[: len(samples) // n * n].reshape(-1, n).pow(2).mean(dim=1) + 1e-12)
    quiet = energy < torch.quantile(energy, 0.95) - QUIET
    best = run = 0
    for i in range(int(a / FRAME), min(int(b / FRAME) + 1, len(quiet))):
        run = run + 1 if quiet[i] else 0
        best = max(best, run)
    return best * FRAME * 1000


def score(dirs):
    import torch

    for d, paragraphs in align(dirs):
        rows, at = [], 0
        for p, case in enumerate(cases()):
            samples = torch.cat(paragraphs[p]["samples"])
            words, last = paragraphs[p]["words"], 0
            for left, right, expected in case["gaps"]:
                i = next((i for i in range(last, len(words) - 1) if words[i][0] == left and words[i + 1][0] == right), None)
                if i is None:
                    rows.append({"case": p, "pair": f"{left} {right}", "expected": expected, "ms": None, "got": "not found"})
                    continue
                last = i + 1
                ms = longest_quiet(samples, paragraphs[p]["rate"], words[i][2], words[i + 1][1])
                rows.append({"case": p, "pair": f"{left} {right}", "expected": expected, "ms": ms, "got": classify(ms)})
        for r in rows:
            r["ok"] = passes(r["expected"], r["ms"])
        json.dump(rows, open(os.path.join(d, "pauses.json"), "w"), indent=1)
        print(f"\n{os.path.basename(os.path.normpath(d))}")
        for r in rows:
            ms = "" if r["ms"] is None else f"{r['ms']:.0f} ms"
            print(f"  {'ok  ' if r['ok'] else 'MISS'} {r['case']:>2} {r['pair']:<22} {r['expected']:<6} {ms:>7} {r['got']}")
        print(f"{sum(r['ok'] for r in rows)} of {len(rows)} boundaries in their class")
        for c in ("none", "comma", "long"):
            ms = sorted(r["ms"] for r in rows if r["expected"] == c and r["ms"] is not None)
            if ms:
                print(f"  {c:<5} {sum(r['ok'] for r in rows if r['expected'] == c)} of {len(ms)}, median {ms[len(ms) // 2]:.0f} ms, range {ms[0]:.0f} to {ms[-1]:.0f} ms")


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "text":
        with open(sys.argv[2], "w", encoding="utf-8") as f:
            f.write("\n\n".join(c["text"] for c in cases()) + "\n")
    elif len(sys.argv) > 2 and sys.argv[1] == "score":
        score(sys.argv[2:])
    else:
        sys.exit(__doc__)
