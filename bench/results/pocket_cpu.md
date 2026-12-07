# Pocket on the M1

Five alternating release runs per build on an 8 GB M1 MacBook Air. Both builds ran
`berang-say time pocket bench/corpus.json <model-folder>` with Alba and the P1 warmup.
Main at `60b40d9` used the MLX checkpoint. C8 used the INT8 ONNX checkpoint and the bundled
ONNX Runtime 1.32.0 library. FlowLM used three threads and the Mimi decoder used two.

| Metric | Main, MLX GPU | C8, ONNX CPU |
| --- | ---: | ---: |
| First audio on the warm paragraph (s) | 0.076 (0.074–0.134) | 0.070 (0.063–0.080) |
| Work per second of speech on the long passage (s) | 0.388 (0.373–0.468) | 0.163 (0.145–0.206) |
| Peak process footprint (MiB) | 842.0 (834.3–855.4) | 501.5 (496.5–501.7) |
| Long passage audio (s) | 127.92 (125.12–130.40) | 127.52 (124.48–130.64) |

Values are medians with ranges. `/usr/bin/time -l` reports peak footprint, including GPU buffers.
Each run generated audio for every sentence. Output lengths vary because Pocket samples.

| Run | Main first (s) | C8 first (s) | Main work (s/s) | C8 work (s/s) | Main memory (MiB) | C8 memory (MiB) |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0.078 | 0.063 | 0.381 | 0.145 | 855.4 | 496.5 |
| 2 | 0.076 | 0.080 | 0.388 | 0.206 | 834.3 | 501.0 |
| 3 | 0.074 | 0.070 | 0.468 | 0.148 | 847.9 | 501.7 |
| 4 | 0.076 | 0.070 | 0.388 | 0.168 | 842.0 | 501.5 |
| 5 | 0.134 | 0.065 | 0.373 | 0.163 | 834.6 | 501.5 |

The signed app played 523 words with Alba at 3× and output volume 8. The audio queue recorded
zero underruns over 55.57 seconds. The app quit, and its settings, model folder, and output volume
matched their original state.

Separate sampling runs placed most of the CPU work inside ONNX Runtime. The stacks included
matrix multiplication and attention cache updates in FlowLM, and convolution in Mimi. Main
spent that time in MLX evaluation and the Metal driver. Other apps stayed open during the
paired runs, and the ranges include the resulting variation.

The Candle spike used `pocket-tts` 0.6.2 with Accelerate and four vecLib threads. Its one release
run under build load took 0.086 s to first audio and 0.915 s of work per second of speech, with a
peak footprint of 920.1 MiB. C8 uses the ONNX Runtime library already bundled by C7.
