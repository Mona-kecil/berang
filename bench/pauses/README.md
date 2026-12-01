# Pauses

Scores the silence the voice leaves at chosen word boundaries, through `berang-say`, so Berang's own text cleanup and voice steps are in the path.

```sh
bench/pauses/run.sh [-o DIR] [kitten] [phonon]
```

`cases.json` holds 14 short texts and 47 boundaries. A boundary is two spoken words, such as `per` and `project`, with the class its pause should be in:

| Class | Where | Passes when the pause is |
|---|---|---|
| none | inside a joined word (`per-project`, `twenty-one`), between a month and its day, between ordinary words | under 120 ms |
| comma | a comma, semicolon, colon, or dash | under 500 ms. A voice may skip a comma's pause, but it never ends the sentence there. |
| long | a sentence end, inside a chunk or between two chunks | 500 ms or more |

The words are found in the text Berang sends to the voice, played chunk after chunk as the player does. wav2vec2 aligns them to the audio, as in `bench/timing`. The pause is the longest run of quiet 10 ms frames between the two words' sounds. A frame is quiet when it is 30 dB under the text's loud frames. The first run downloads wav2vec2, about 360 MB. Kitten needs Berang installed, for its Metal shaders; Phonon is skipped when it isn't.

## Thresholds

The first run measured the pauses with no class in mind, and the thresholds came from that audio:

- 120 ms: the 21 `none` boundaries ran from 0 to 90 ms on both voices. The limit is one frame above, with room for noise.
- 500 ms: the commas ran up to 360 ms on Kitten and 280 ms on Phonon. The sentence ends ran from 690 ms up. The limit sits halfway between 360 and 690, rounded.

The same thresholds serve both voices. They are fitted to today's audio, so the score shows regressions from here and does not prove the voices pause well.

## Results

M1, 8 GB, macOS 26.6.2, on 2026-12-01 at commit c826cc6 plus this bench:

| Voice | In class | none | comma | long |
|---|---|---|---|---|
| Kitten, eleanor | 47 of 47 | 21 of 21, median 10 ms, max 90 ms | 16 of 16, median 110 ms, max 360 ms | 10 of 10, median 910 ms, min 740 ms |
| Phonon | 47 of 47 | 21 of 21, median 0 ms, max 90 ms | 16 of 16, median 210 ms, max 280 ms | 10 of 10, median 770 ms, min 690 ms |

Findings:

- Kitten often skips a comma's pause: 8 of its 16 are under 100 ms, against 2 of 16 on Phonon (`spring, and`, `yes, it`, and the list commas).
- The dash in `simple — walk` is a comma-sized pause on both voices, 110 ms on Kitten and none on Phonon, not a sentence end.
- Run to run, a boundary's pause moves by up to 60 ms (`six and` read 350 ms, then 290 ms), so a result near a limit can flip.

## Does it catch a regression?

With the hyphen rewrite in `Kitten2.say` turned off (8f98a5f), Kitten scored 47 of 47. It did not catch it. Without the rewrite the joined words' pauses ran from 0 to 60 ms, the same as with it. The word starts after 6 of the 10 joined words moved 40 to 120 ms later, and the sentence with six hyphens ran 225 ms longer. So the dash stretches the sound without leaving silence, and this check measures silence, which Kitten no longer leaves there. Today's Misaki and model may not make the pause that 8f98a5f describes at all.

It would catch a pause made by a chunk boundary, such as the cut at the first comma (34be397) or between a date and its year (12ccd0a). The chunk's end counts as a sentence end, 690 ms or more, and its row expects a comma. That was reasoned from the sentence-end rows and not run, because it needs the old chunker back.
