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
