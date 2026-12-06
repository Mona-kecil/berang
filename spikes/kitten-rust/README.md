# Kitten TTS 2 nano in Rust (spike P3)

Verdict: **go**, with one condition on how ONNX Runtime is linked (see Speed).

On an M1 at 4 threads, Eleanor speaks as fast as the Python ONNX build and under both limits. Rust scores exactly what Swift scores on all three `bench/sounds` files. The phonemes of `bench/corpus.json` match Swift's in 31 of 36 sentences, and the 5 others differ only in where a function word is stressed.

## Crates

| Piece | Choice | Why |
|---|---|---|
| Words to phonemes | `misaki-rs` 0.11.0, `default-features = false` | A port of Misaki 0.9.4 with its own POS tagger and tokenizer. Its default `espeak` fallback needs espeak-ng (C, GPL), so it is off. |
| Unknown words | `src/bart.rs`, 340 lines | The same BART as `mlx-audio-swift`'s `EnglishFallbackNetwork`, on `f32` loops and the 3 MB `us_bart.safetensors`. It gave the same phonemes as Swift for 47 of 47 made-up and rare words (`scripts/oov.tsv`). It plugs into `misaki-rs` through its `Fallback` trait. |
| Lexicons | Berang's installed `us_gold.json` and `us_silver.json` | 236 gold entries differ from the ones inside `misaki-rs` (for example "intentionally"). `--embedded-lexicons` uses the built-in ones instead, and scores the same on all three sounds files. |
| Heteronyms | `src/heteronyms.rs`, a rule-for-rule port | `tests/heteronyms.rs` is `HeteronymsTests.swift` case for case. All 8 tests pass. |
| Model | `ort` =2.0.0-rc.15, `default-features = false`, `load-dynamic` | See Speed. |
| Kitten 2 glue | `src/kitten.rs` | Tokens, voice style row by token count, trimming, 5 ms fades, 0.15 s pause, and the 350-phoneme pieces of `Kitten2+Text.swift`. |

Not usable: `kitten-tts-rs` 0.2.2 and `kittentts` 0.4.1. Both are ports of Kitten 0.8. They phonemize with espeak-ng and map phonemes through the old StyleTTS2 symbol table, not Kitten 2's `vocab.json`, so they would feed the model the wrong tokens. They also pin `ort` rc.12 and rc.11, which cargo cannot unify with rc.15. I read their sources and did not run them.

Two places where the Rust port deliberately differs from `misaki-rs`, both to match Swift:

- `mark_read_present`: Apple's tagger never reports a past tense, so Swift says "read" as "reed" unless a rule is sure of "red". The spaCy-style tagger in `misaki-rs` often reports one ("I read every night" came out "red"), so unmarked "read" is marked present.
- A closing `.`, `!`, or `?` that `misaki-rs` drops after a single capital ("plan B.", "R&D.") is put back.

## Pronunciation

`scripts/check_pronunciation.sh` ran it. Both sides see the same text, cleaned by Swift's `prepare` (the cleanup is not ported here). Swift phonemes come from `berang-say sounds`, which prints what it said for each failing case.

| File | Swift | Rust | Identical phonemes |
|---|---|---|---|
| `cases.tsv` | 50 of 50 | 50 of 50 | 48 of 50 |
| `held-out.tsv` | 65 of 66 | 65 of 66 | 64 of 66 |
| `fresh.tsv` | 38 of 38 | 38 of 38 | 37 of 38 |
| `corpus.json` | | | 31 of 36 |
| `scripts/oov.tsv` | | | 47 of 47 |

The one miss in `held-out.tsv` is the same case on both sides ("A.B. testing" says "ɐ", not the letter "ˈA").

All 10 differences (`results/phoneme-differences.txt`) move one stress mark on one word, never a vowel or consonant:

- "that" (6 sentences): Rust says `ðˈæt`, Swift `ðæt`. Apple tags it a conjunction, and the spaCy-style tagger a determiner.
- "That" starting a sentence (2 sentences, "That's" and "That gap"): Rust says `ðˈæt`, Swift `ðˌæt`.
- "will" and "would" at the end of a sentence (2 sentences): Rust says `wˈɪl` and `wˈʊd`, Swift `wɪl` and `wʊd`. The lexicon marks these stressed when nothing follows, and Swift's lexicon port does not.

Against Kitten's own training frontend (Python Misaki with the spaCy tagger, `scripts/reference_phonemes.py`, no Heteronyms rules), Rust is equal on 29, 45, 54, and 31 sentences of `corpus`, `cases`, `held-out`, and `fresh`, and Swift on 25, 43, 52, and 30. Swift matches that frontend on none of the 10 differing sentences, and Rust on 9. The tenth also differs from it on "read", which is the Heteronyms rule's choice. So Rust is no further from what the model was trained on.

## Speed

`scripts/bench.sh`: 5 rounds, Rust and the Python ONNX adapter alternating, voice Eleanor, 4 threads, warm voice, one sentence at a time, `para` and `long` of `bench/corpus.json`. Another agent was compiling a large Rust project the whole time. `scripts/bench.sh` waits for the 1-minute load average to drop under 2 before each run: the 10 runs started at 1.87 to 1.99 (`results/bench-loads.tsv`).

| Build | First audio, `para` | Work per second of speech, `long` |
|---|---|---|
| Rust (this spike) | 0.301 s (0.299 to 0.304) | 0.049 (0.049 to 0.049) |
| Python ONNX, same run, same ONNX Runtime library | 0.298 s (0.296 to 0.299) | 0.048 (0.048 to 0.051) |
| Swift MLX, given baseline | 0.26 s | 0.041 |
| Python ONNX CPU, given baseline | 0.32 s | 0.057 |
| Limit | under 0.33 s | under 0.33 |

Both limits pass with room. Rust and Python are not measurably different. Swift's baseline is 0.04 s sooner to first audio, and I did not remeasure it.

Checklist answers:

- Limiter: ONNX int8 inference is 0.047 of the 0.049. Phonemes cost 0.001 (0.21 s over the 25 sentences of `long`). Rust is not the limit, so it matches Python, whose time is the same model call.
- Work happened: 5 sentences in `para` and 25 in `long` each gave audio, 0 empty sentences, 0 stall. `para` is 29.675 s of audio from Rust and 29.725 s from Swift.
- Pauses: the Rust figure leaves Kitten's 0.15 s pauses out of the seconds of speech. With them counted it is 0.048.
- Memory: 412 MB peak resident for the `long` run (`/usr/bin/time -l`). The plan's number to beat for C7 is 1172 MB. Loading both lexicons into maps is about 90 MB of it.
- Cold start: 0.19 s for the first call after the model loads, and 0.3 to 0.4 s to load.

The condition. The first Rust build was 10 times slower than Python. Single runs of `para`, while the machine was busy (load 4 to 9), so only the order matters:

| ONNX Runtime | `ort` features | Work per second of audio |
|---|---|---|
| Static build `ort` downloads (1.31) | default | 0.55 |
| Static build `ort` downloads (1.31) | no `api-22` | 0.41 |
| Official 1.31.0 library | default | 0.18 |
| Official 1.32.0 library | default | 0.23 |
| Official 1.31.0 library | no `api-22` | 0.063 |
| Official 1.32.0 library | no `api-22` | 0.060 |

Two causes, each worth 3 to 6 times. The default features turn on `api-22`, and `ort` then calls `SessionOptionsSetEpSelectionPolicy(MaxEfficiency)`, so ONNX Runtime may choose a device itself. I did not confirm which device it chose. CoreML is linked into the static build and I inferred that it picked it. The static library `ort` downloads is also slow on CPU even without that policy, and I did not find why. `Cargo.toml` therefore turns off the default features and loads the official library at run time from `ORT_DYLIB_PATH`.

The libraries I used came out of the Python wheels (`onnxruntime` 1.32.0 in the bench env, and 1.31.0 downloaded with `pip download`), which are the official build. The Microsoft release tarball URL I tried returned 404. To ship, Berang must bundle one official library per platform and set the path at start-up.

## Listening

`listen/para-rust.wav` and `listen/para-swift.wav`, `para` from `bench/corpus.json` in Eleanor, gitignored. Swift came from `berang-say synth listen/para.txt listen/swift/chunks kitten/eleanor`, chunks joined by `scripts/join_wavs.py`. Not yet heard by the owner.

One difference the ears may catch that has nothing to do with phonemes: Swift runs the float32 PyTorch weights on MLX, and Rust runs the int8 ONNX graph, as Python does.

## Portability

`cargo check --release` passes for `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`, and `x86_64-pc-windows-gnu` (`results/portability.txt`), run on the Mac. No dependency needs a C compiler or system library: `misaki-rs` has espeak off and `ort` links nothing. I did not link or run on either system.

## Gaps

- Text cleanup (`Speakable.prepare`) is C2. Both sides here take Swift's chunks.
- The owner has not listened.
- Nothing ran on Windows or Linux, and no x86 CPU was timed. The int8 model may run differently there.
- The official ONNX Runtime libraries for Windows and Linux were not fetched or tried. Their speed is assumed to match the Mac's official library, because the slow part was `ort`'s own packaging.
- The cause of the static build's slowness, and the device the efficiency policy picked, are unproven.
- Only Eleanor was run. Other voices share the same code path.
- No TLA+ model: the spike has no state beyond one call.

## Run it

```sh
cd spikes/kitten-rust
cargo build --release
cargo test --release
export ORT_DYLIB_PATH=<official libonnxruntime>   KITTEN_MODEL=<folder of kitten-tts-2-nano>
target/release/kitten-rust phonemes "She lives in Jakarta."
target/release/kitten-rust sounds --prepared <prepared.json> bench/sounds/cases.tsv
target/release/kitten-rust bench bench/corpus.json <out-dir> --passages para,long
```

`--g2p <dir>` names Misaki's lexicons and BART (default: where Berang installs them). `scripts/check_pronunciation.sh <out-dir>` and `scripts/bench.sh <out-dir>` reproduce the tables, with `BERANG_BENCH` pointing at a checkout that has `bench/envs`, `bench/models`, and the Swift build.
