# L1 validation

Measured on Omarchy with Hyprland, an Intel Core i5-11400H, and 12 logical CPUs. Rust 1.100.0,
Google Chrome 157.0.8103.78, GTK 3.24.52, release build, Phonon 31m q8, 1× playback, 48 kHz stereo output. The voice was ready before each Read.
The final build warms the voice silently before `voice ready`, which took 1.31 s on this run.

## Audio onset

Chromium passed the 500 ms target in all five runs. Its median was 314.6 ms, with a range of 293.9 to 352.1 ms.
The AT-SPI tree median was 112.5 ms, with a range of 106.3 to 132.4 ms.
The GTK text view's median was 133.6 ms, with a range of 122.5 to 154.6 ms.

Timing starts immediately before sending the tray's `com.canonical.dbusmenu.Event(1, "clicked", ...)` on the
session bus. Timing ends when the default output's monitor first produces an absolute sample above 0.0001.
`parec` captures 48 kHz float stereo with a requested 5 ms latency. Each run first verifies 300 ms of silence.
All ten baselines were zero. Monitor detection includes capture buffering. It does not measure acoustic speaker latency.
The player is closed through its AT-SPI action between runs. There were no missing onsets, fallback readings, or
reported device errors. These are menu-dispatch measurements, not physical pointer-to-menu measurements.

| App | Run | Menu dispatch to sound (ms) | AT-SPI tree (ms) | First audio queued (ms) |
|---|---:|---:|---:|---:|
| Chromium | 1 | 352.1 | 132.4 | 320 |
| Chromium | 2 | 309.8 | 106.3 | 277 |
| Chromium | 3 | 293.9 | 112.5 | 267 |
| Chromium | 4 | 314.6 | 111.6 | 284 |
| Chromium | 5 | 316.3 | 114.1 | 288 |
| GTK | 1 | 128.1 | 11.7 | 102 |
| GTK | 2 | 154.6 | 12.4 | 126 |
| GTK | 3 | 133.6 | 15.2 | 107 |
| GTK | 4 | 139.2 | 11.1 | 110 |
| GTK | 5 | 122.5 | 15.3 | 95 |

The Chromium runs read the same Wikipedia paragraph, starting with "The word otter derives". Logs confirm 79 blocks,
start block 6, and screen-based start on every run. A crop of the test browser confirmed that paragraph at the top.
The GTK runs read "Paragraph 13", start block 12, in a 60-paragraph test text. A crop confirmed that start too.
Menus and Wikipedia navigation were absent from the readings and saved-page expected output.

The initial implementation serialized D-Bus requests. An unmeasured diagnostic pass identified those round trips
as the tree-read cost. The final adapter batches metadata requests across nearby branches. The final log separates
tree extraction, first-paragraph preparation (0.6 to 0.9 ms), and audio queued. Synthesis and output buffering account
for most of the remaining delay. No compiler was running during the final measurements. Load average was 0.70 at
completion on 12 logical CPUs; unrelated background work was left alone.

## Correctness and cleanup

- `cargo +1.100.0 test --manifest-path core/Cargo.toml --workspace` passes, including both Linux saved pages.
- `cargo +1.100.0 test --manifest-path app/Cargo.toml` passes all eight tests.
- `cargo +1.100.0 clippy --manifest-path app/Cargo.toml --all-targets -- -D warnings` passes.
- Closing while an AT-SPI read was pending produced no audio.
- TLC checks all 14 reachable states of `ReadApp`. Disabling each safeguard separately violates `SafeRead`.
- Chromium used a throwaway profile under `/tmp`, with no force-accessibility flag. Enabling the bus did not add a
  tree to an already-running browser. Page reload did not help. Restart after enabling did.
- No GTK editor was installed. A Python GTK 3 text view with a menu was used instead. Its process inherited
  `NO_AT_BRIDGE=1` initially; restarting only that test process without the variable exposed the tree.
- The missing Rust clippy and rustfmt components were installed through rustup without sudo. No system packages,
  gsettings, Hyprland configuration, or files in `/etc` were changed.
- Volume was lowered from 100% to 3% for playback, then restored. `IsEnabled` was restored to its original false
  value after testing. No `ScreenReaderEnabled` property was present. Only test windows and Berang were closed.

## Not checked

The Omarchy shell exposes no accessible tray items, so Read was dispatched through its actual D-Bus menu rather than
through a pointer click. Opening the shell's tray popup and whether that popup changes the active window still need
owner review. No target-memory workaround is claimed for that unverified behavior.

Firefox, LibreOffice, Electron renderer content, other Linux desktops, Windows, and macOS were not tested live.
Clipboard fallback was observed and logged with an empty text clipboard. The owner's image clipboard was left alone.
No voice accuracy or long-reading underrun benchmark was run.

## Owner review follow-up

The owner review started Chromium at block 22, "The first genus of otter", while the original
validation started at block 6, "The word otter derives". Both starts returned 79 blocks. The first
prepared chunk at block 22 had 20 words, including a page citation. Block 6 had 12 words.
In the owner log, the three slow runs took 127 to 143 ms to read the tree and 0.4 to 0.5 ms
to prepare the paragraph. They queued audio at 558 to 589 ms after Read. The original
block 6 runs queued it at 267 to 320 ms. The voice was ready before the runs in both logs.

Phonon's CPU backend synchronizes its xn workers for each operation. The default pool uses
logical CPUs. On this six-core, 12-thread machine, a smaller pool shortened synthesis in a
standalone probe and in the app. The Linux app now sizes the pool to the physical core count
when it is smaller than the available logical CPU count. The log measures first synthesis
and enqueue separately.

The table shows five paired runs per row on the same Chrome version and machine. The builds
alternated at both scroll positions in a throwaway Wayland Chrome profile. This time the profile
used `--force-renderer-accessibility` because its tree otherwise lacked page content. The voice
was warm, both builds used release mode, and the same D-Bus and audio monitor method was used.
All 20 silence checks passed, and every Read started at the expected block. There were no
clipboard fallbacks or missing audio onsets. End-of-speech underruns were outside this measurement.

All times are in milliseconds. Stage values are medians. The last column subtracts the app’s queue time
from the external onset time, so it includes tray dispatch and monitor buffering.

| Start | CPU pool | Audio onset median (range) | Tree | Prepare | Open audio | Synthesize | Enqueue | Audio queued | Onset minus queue time |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Block 6 | Logical CPUs | 302.2 (291.3 to 343.0) | 111.0 | 0.6 | 11.9 | 140.9 | 0.04 | 276 | 25.8 |
| Block 6 | Physical cores | 248.5 (232.6 to 268.8) | 104.8 | 0.6 | 11.1 | 102.6 | 0.04 | 223 | 30.2 |
| Block 22 | Logical CPUs | 462.9 (444.5 to 495.4) | 116.1 | 0.4 | 11.4 | 295.3 | 0.06 | 435 | 27.9 |
| Block 22 | Physical cores | 377.5 (339.8 to 387.7) | 101.6 | 0.4 | 11.1 | 200.0 | 0.05 | 346 | 28.7 |

The fixed build's block 22 onsets were 380.6, 377.5, 344.9, 339.8, and 387.7 ms.
The logical-pool result varied with conditions. An earlier paired pass on the same instrumented
build took 746.3 ms median at block 22, with a 554.0 ms synthesis median. Machine load was higher
in that pass. The owner log did not measure synthesis separately, so its exact CPU contribution
cannot be recovered.
