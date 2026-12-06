"""Prints gpu_vs_cpu.sh's results: per engine and side, the median and range over rounds.

first audio: seconds from a paragraph's text to its first sound (the "para" passage, on a warm voice).
speed: seconds of work per second of audio on the 25-sentence "long" passage; Berang reads at up to 3x, so it
must stay under 0.33 for the voice to keep up.
memory: the process's peak memory footprint, which counts GPU buffers on Apple silicon.
"""
import glob
import json
import os
import re
import statistics

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "results_gpu_vs_cpu")


def footprint(err):
    m = re.search(r"(\d+)\s+peak memory footprint", open(err).read())
    return int(m.group(1)) / 2**20 if m else None


def runs(engine, side):
    out = []
    for err in sorted(glob.glob(f"{ROOT}/{engine}/{side}/r*.err")):
        base = err[:-4]
        metrics = base + ".json" if side == "gpu" else base + "/metrics.json"
        text = open(metrics).read().strip() if os.path.exists(metrics) else ""
        if not text:
            continue
        # berang-say's model loaders log a line or two before its one line of JSON.
        m = json.loads(text.splitlines()[-1] if side == "gpu" else text)
        by = {p["id"]: p for p in m["passages"]}
        out.append({"first": by["para"]["first_audio_s"], "rtf": by["long"]["rtf"], "stall": by["long"]["stall_s"],
                    "empty": sum(p["empty_sentences"] for p in m["passages"]), "mem": footprint(err)})
    return out


def cell(xs, fmt):
    xs = [x for x in xs if x is not None]
    if not xs:
        return "-"
    return f"{fmt.format(statistics.median(xs))} ({fmt.format(min(xs))}–{fmt.format(max(xs))})"


print("| voice | runs on | rounds | first audio s | speed (s per s of audio) | stalls s | silent sentences | peak memory MB |")
print("|---|---|---|---|---|---|---|---|")
for engine in ["phonon", "kitten", "pocket"]:
    for side, label in [("gpu", "Mac app"), ("cpu", "CPU, 4 threads")]:
        r = runs(engine, side)
        print(f"| {engine} | {label} | {len(r)} | {cell([x['first'] for x in r], '{:.3f}')} | "
              f"{cell([x['rtf'] for x in r], '{:.3f}')} | {cell([x['stall'] for x in r], '{:.2f}')} | "
              f"{sum(x['empty'] for x in r)} | {cell([x['mem'] for x in r], '{:.0f}')} |")
