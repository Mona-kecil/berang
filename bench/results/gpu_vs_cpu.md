# Mac app vs CPU, per voice

Each voice as the Mac app runs it (Phonon on Core ML, Kitten and Pocket on the GPU through MLX) and as a Windows or
Linux build would run it (on the CPU, 4 threads), on an M1 MacBook Air with 8 GB. Medians of 5 rounds per side,
alternating, with the range. Made by `bench/gpu_vs_cpu.sh` on 2026-12-06; `python3 bench/gpu_vs_cpu.py` prints it.

To keep up at 3×, a voice must make each second of speech in under 0.33 s.

| voice | runs on | rounds | first audio s | speed (s per s of audio) | stalls s | silent sentences | peak memory MB |
|---|---|---|---|---|---|---|---|
| phonon | Mac app | 5 | 0.016 (0.015–0.017) | 0.052 (0.052–0.054) | 0.00 (0.00–0.00) | 0 | 86 (85–111) |
| phonon | CPU, 4 threads | 5 | 0.010 (0.010–0.011) | 0.044 (0.044–0.045) | 0.00 (0.00–0.00) | 0 | 325 (315–329) |
| kitten | Mac app | 5 | 0.262 (0.259–0.268) | 0.041 (0.041–0.042) | 0.00 (0.00–0.00) | 0 | 1172 (1146–1192) |
| kitten | CPU, 4 threads | 5 | 0.322 (0.315–0.331) | 0.057 (0.055–0.058) | 0.00 (0.00–0.00) | 0 | 756 (756–761) |
| pocket | Mac app | 5 | 0.076 (0.075–0.077) | 0.359 (0.357–0.362) | 0.00 (0.00–0.00) | 0 | 837 (831–839) |
| pocket | CPU, 4 threads | 5 | 0.058 (0.056–0.061) | 0.235 (0.233–0.235) | 0.00 (0.00–0.00) | 0 | 1085 (1083–1088) |

- First audio is from the "para" passage's text to its first sound, on a warm voice. Speed is from the 25-sentence
  "long" passage.
- Peak memory is the process's peak footprint, which counts GPU buffers.
- Both sides read the same text with the same voice (Phonon's default, Kitten's Eleanor, Pocket's Alba). On the long
  passage, their audio differs in length by 6% for Phonon, under 1% for Kitten, and 8% for Pocket, which samples.
- The CPU side runs the voices' own Python packages (`ptts`, `kittenml` on ONNX Runtime, `pocket-tts` on
  PyTorch), as in `bench/adapters`. Kitten's CPU side turns text into sounds with kittenml's own step, not Misaki.
- Not profiled: the numbers show which side is faster, not why.
