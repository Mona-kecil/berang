"""Joins the chunk WAVs `berang-say synth` wrote, in manifest order, into one WAV.

usage: join_wavs.py <chunks-dir> <out.wav>
"""
import json
import sys
import wave

chunks, out = sys.argv[1:3]
manifest = json.load(open(f"{chunks}/manifest.json"))
frames, params = [], None
for entry in manifest:
    with wave.open(f"{chunks}/{entry['wav']}") as w:
        params = params or w.getparams()
        frames.append(w.readframes(w.getnframes()))
with wave.open(out, "wb") as w:
    w.setparams(params)
    w.writeframes(b"".join(frames))
print(out, sum(len(f) for f in frames) // 2 / params.framerate, "s")
