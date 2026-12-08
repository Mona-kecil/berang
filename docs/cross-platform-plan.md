# Berang on Windows and Linux: plan

## What changes

Berang moves to Rust. A Rust core takes over everything that isn't drawing windows: text cleanup, the page reader's
rules, files, voices, audio, and the player's state machine. The Swift Mac app switches to that core first, so Mac
users prove it in daily use. One GPUI app runs on the same core. Omarchy and macOS reach beta first. Windows is
in alpha: the first reader is merged, and real hardware testing is still ahead.

Facts this plan stands on:

- On an M1, every voice is fast enough on the CPU, which is how it runs on Windows and Linux. Medians of 5
  alternating rounds, 4 threads ([bench/gpu_vs_cpu.sh](../bench/gpu_vs_cpu.sh)):
  Phonon 0.010 s to first sound and 0.044 s of work per second of speech; Kitten 0.32 s and 0.057 s; Pocket 0.058 s
  and 0.235 s. To keep up at 3×, a voice must stay under 0.33 s for both.
- Today's Mac app makes Pocket at 0.36 s per second of speech on the GPU, which is too slow for 3×. Moving Pocket to
  the CPU fixes that.
- GPUI (Zed at `344bcda`, 2026-12-06) runs on macOS, Windows, and Linux on Wayland and X11. It has a non-activating
  floating panel on Mac, a topmost tool window on Windows, Wayland layer-shell windows, and AccessKit accessibility on
  all three. It has no tray icon or global shortcuts, and can't pass clicks through a window on Mac or Windows. The
  last crates.io release (0.2.2) is from October 2025, so Berang pins a Zed git commit.
- The page reader already works on a saved, platform-free copy of the accessibility tree (`SavedNode`, the format
  of the 29 test pages). That copy becomes the contract between the core and each system's adapter.

## Decisions

- **Shortcuts.** Mac shortcuts (G3) are unpaused: the owner reopened them. Windows shortcuts (W2) stay paused. Omarchy has
  its shortcut (L2).
- **Windows signing.** Windows ships unsigned. SmartScreen warns on every download, and the README explains how to
  run Berang anyway.
- **M3 approved.** The owner approved switching the Mac release to the GPUI app on 2026-12-08.
- **Windows paused.** The owner paused Windows progress after W5 on 2026-12-08. W2 (shortcuts) stays paused as before.
- **Mac signing stays the Berang certificate.** Every release so far, 0.1.15 included, is signed with the self-signed
  Berang certificate, with no team and no notarization. macOS keeps Accessibility and Screen Recording for the same
  bundle ID and certificate, and `install.sh` checks the certificate's hash, so M3 keeps it. A Developer ID
  certificate would change the designated requirement and ask every user for both permissions again. Notarizing is a
  separate decision for the owner.

## Linux target: Hyprland on Omarchy

The owner runs Omarchy, which is Arch Linux with the Hyprland desktop. Linux work targets it first, because it is the
only Linux desktop the owner can test on:

- Hyprland lets apps float windows over others (layer-shell), so the floating player and the highlight work as on the
  Mac.
- Omarchy ships `xdg-desktop-portal-hyprland`, so the shortcut and screen-area capture go through portals. Its bar
  has a tray.
- Berang registers a read action through the GlobalShortcuts portal. If the portal is unavailable, the user can
  bind `berang-app --read` in Hyprland.
- Berang ships through the AUR. Updates come through pacman and AUR helpers. Linux needs no in-app updater.

GNOME and KDE stay supported in code (a normal player window on GNOME, layer-shell on KDE), but nobody tests them live.
README says so until someone does.

## Test machines

Unit tests run on GitHub's macOS, Windows, and Ubuntu runners. Live checks need a desktop session: the owner's Mac, the
owner's Omarchy laptop, and eventually a Windows 11 machine. Follow AGENTS.md's testing rules. Save and restore
settings, press keys only into a window you own, and capture only Berang's windows.

## Order

The Rust text and shortcut work (C2–C5), Phonon with audio out (T3), and the thin GPUI app (T4) are merged.
The thin app reads other apps on Omarchy (L1) and on Windows in alpha (W1).

1. Land the voice and audio PRs.
2. Run two tracks in parallel.
   - Mac: C10, then G1–G4, then M1–M3.
   - Omarchy: L3, L2, L4, then L5.
3. Release the Omarchy and macOS betas.
4. Do Windows W2–W5 last. W2 stays paused until the owner reopens shortcut work there.

## PRs by phase

| Phase | PR | Title | Waits for | Review-gated |
|---|---|---|---|---|
| 0 | P1 | GPU-vs-CPU benchmark | trunk | |
| 0 | P2 | Spike: GPUI windows on three systems | trunk | yes |
| 0 | P3 | Spike: Kitten in Rust | trunk | yes |
| 1 | C1 | Rust workspace, linked into the Mac app | trunk | |
| 1 | C2 | Text cleanup in Rust ✓ | C1 | |
| 1 | C3 | Page reader in Rust ✓ | C1 | |
| 1 | C4 | Files and reading positions in Rust ✓ | C1 | |
| 1 | C5 | Shortcut rules in Rust ✓ | C1 | |
| 1 | C6 | Phonon through the core | C1 | yes |
| 1 | C7 | Kitten through the core | C1, C2, P3 | yes |
| 1 | C8 | Pocket through the core | C1 | yes |
| 1 | C9 | Audio out in Rust | C1 | yes |
| 1 | C10 | Player state machine in Rust | C2–C9 | yes |
| Thin app | T3 | Phonon and audio out ✓ | C2, C3 | |
| Thin app | T4 | GPUI tray and floating player ✓ | T3, P2 | yes |
| 2 | G1 | GPUI app: window, voices, settings | C10, P2 | yes |
| 2 | G2 | GPUI app: floating player and tips | G1 | yes |
| 2 | G3 | GPUI app: tray menu and Mac shortcuts ✓ | G1, C5 | yes |
| 2 | G4 | GPUI app: highlight overlay | G2 | yes |
| 3 | W1 | Windows: read other apps ✓ (alpha) | C3, G1 | |
| 3 | W2 | Windows: shortcuts | G3 | yes |
| 3 | W3 | Windows: highlight | W1, G4 | yes |
| 3 | W4 | Windows: screen area and images | G1 | |
| 3 | W5 | Windows: installer and updates | W1–W4 | yes |
| 4 | L1 | Linux: read other apps ✓ | C3, G1 | |
| 4 | L2 | Linux: shortcuts through the desktop portal | L3 | yes |
| 4 | L3 | Linux: player placement and highlight on Hyprland | L1 | yes |
| 4 | L4 | Linux: screen area and images | L2 | |
| 4 | L5 | Linux: AUR package | L4 | yes |
| 5 | M1 | Mac adapters in Rust | G1–G4 | |
| 5 | M2 | Mac parity check | M1 | yes |
| 5 | M3 | Retire the Swift app | M2 | yes |

### Where the code lives

- `core/`: a Cargo workspace. `text` (cleanup, Heteronyms, page reader, files, positions, shortcut rules), `voice`
  (engines, downloads, audio out), `session` (the player's state machine), and `ffi` (UniFFI bindings for the Swift
  app, deleted in M3).
- `app/`: the GPUI app, with `platform/{mac,windows,linux}` for reading other apps, shortcuts, tray, overlay, and
  OCR.
- `mac/`: the Swift app until M3. `mac/Model` moves to `model/` in C1, since the models describe Berang on every
  system.

---

## Phase 0: settle the unknowns

### P1 · GPU-vs-CPU benchmark

- [ ] Waits for: trunk
- [ ] Files: `bench/gpu_vs_cpu.sh`, `bench/gpu_vs_cpu.py`, `mac/Sources/berang-say/main.swift` (`time` command),
  `bench/results/gpu_vs_cpu.md`, `.gitignore`, `README.md` (engine benchmark section)
- [ ] Change: commits the harness that produced the numbers above.
- [ ] Result: `POCKET_MLX=<folder> bench/gpu_vs_cpu.sh && python3 bench/gpu_vs_cpu.py` prints the table.
- [ ] Unit: `swift build` passes in CI.
- [ ] Live: rerun on the owner's Mac; each median falls inside the recorded range.
- [ ] Perf: this PR is the baseline. Later voice PRs compare to it.

### P2 · Spike: GPUI windows on three systems

A throwaway app under `spikes/gpui-windows`, like `spikes/pocket-mlx`. It answers whether GPUI can do Berang's
windows. Per AGENTS.md, nothing in it ships.

- [ ] Waits for: trunk
- [ ] Files: `spikes/gpui-windows/**`
- [ ] Change: a GPUI app with a floating player that never takes focus, a transparent highlight that clicks pass
  through, and a tray icon (`tray-icon`). Click-through on Mac and Windows uses a few lines of native code on the
  window handle. No global shortcut: `--show-after <seconds>` shows the player while another app is in front.
- [ ] Result: a report in `spikes/gpui-windows/README.md` with one row per system and feature.
- [ ] Unit: none; it is a spike.
- [ ] Live, on Mac, Windows 11, and Omarchy: with TextEdit, Notepad, or a GTK text editor in front, show the player
  with `--show-after`. Pass when the player appears, the text editor keeps keyboard focus, a click on the highlight
  lands in the editor, and VoiceOver, Narrator, or Orca reads the player's buttons.
- [ ] Perf: idle CPU of the spike under 1% and memory under 80 MB, on each system.
- [ ] Go or no-go: if the floating player or the accessibility fails on Mac or Windows, stop and compare Slint and
  native toolkits before G1.

### P3 · Spike: Kitten in Rust

Kitten needs Misaki, which turns words into sounds, and only a Swift version exists. This spike ports it.

- [ ] Waits for: trunk
- [ ] Files: `spikes/kitten-rust/**`
- [ ] Change: Kitten 2 nano on ONNX Runtime (`ort`), Misaki's lexicons and BART fallback in Rust, and the Heteronyms
  rules.
- [ ] Result: a CLI that reads `bench/sounds/*.tsv` and writes WAVs.
- [ ] Unit: phonemes match `berang-say kitten-g2p` on every line of the reference, and `bench/sounds` scores at least
  the Swift scores on `cases.tsv`, `held-out.tsv`, and `fresh.tsv`.
- [ ] Live: the owner listens to `bench/listen` built from both versions and hears no difference in pronunciation.
- [ ] Perf: on the owner's M1 at 4 threads, first sound under 0.33 s and under 0.33 s of work per second of speech
  on `bench/corpus.json`. Baseline: Kitten CPU from P1 (0.32 s and 0.057 s).

---

## Phase 1: the Rust core, used by the Swift Mac app

Each PR moves one piece, switches every Swift caller to the Rust version, and deletes the Swift version in the same
PR. Every PR's perf box uses `bench/release/check.sh` (time to first word, word errors on hard text, highlight drift,
memory), with trunk measured first. A PR fails if time to first word or highlight drift gets 10% worse, or memory
grows by 50 MB.

### C1 · Rust workspace, linked into the Mac app

- [ ] Waits for: trunk
- [ ] Files: `core/**` (workspace, `ffi` crate with one function), `mac/Package.swift` (binary target),
  `mac/build-app.sh`, `.github/workflows/ci.yml` (cargo test on macOS, Windows, and Ubuntu; TLC path),
  `.github/workflows/release.yml`, `mac/Model` → `model/`, `README.md`, `AGENTS.md`
- [ ] Change: builds the core as an XCFramework with UniFFI Swift bindings, which the app and `swift test` link.
- [ ] Result: the app and `swift test` call the core through the bindings. Nothing on screen changes.
- [ ] Unit: `cargo test` on all three runners; a Swift test calls the core's one function.
- [ ] Live: build with `mac/build-app.sh`, launch it, and read a page; `otool -L` shows no dynamic Rust library
  outside the app.
- [ ] Perf: app launch to menu bar icon, measured 5 times on trunk and branch; fails if 10% slower. App size grows
  under 5 MB.

### C2 · Text cleanup in Rust (merged)

- [ ] Waits for: C1
- [ ] Files: `core/text/src/speakable/**`, `core/ffi`, `mac/Sources/Speakable/**` (deleted),
  `mac/Tests/SpeakableTests/**` (deleted), `mac/Sources/Berang/Player.swift`, `mac/Sources/berang-say/main.swift`,
  `mac/Package.swift`
- [ ] Change: `prepare` (chunks with source positions) and `wordStarts` in Rust.
- [ ] Result: Berang says "three point five million dollars" for `$3.5M` and highlights `$3.5M`.
- [ ] Unit: every case in `bench/clean/cases.json`, the same file `clean.py` passes. Port `SpeakableTests`.
- [ ] Live: read a page with money, dates, and a URL in Safari; the highlight lands on each source word.
- [ ] Perf: the shared perf box.

### C3 · Page reader in Rust (merged)

- [ ] Waits for: C1
- [ ] Files: `core/text/src/page/**`, `core/ffi`, `mac/Sources/TextGrab/TextGrab.swift`, `Start.swift`,
  `Geometry.swift`, `mac/Tests/TextGrabTests/**`, `mac/Sources/berang-grab/main.swift`
- [ ] Change: the reading rules (`Reader`, `BlockBuilder`, back matter, skipped parts, start block) work on a tree of
  nodes with a neutral role vocabulary. Swift snapshots the AX tree into that tree. Blocks come back with node
  paths, which Swift maps to `AXUIElement`s for the highlight.
- [ ] Result: every page reads as before.
- [ ] Unit: all 29 saved pages produce their `.md` unchanged, now in `cargo test`. `BlockBuilderTests`,
  `MediaWikiTests`, `BooksTests`, and `PageTests` are ported.
- [ ] Live: on a Wikipedia article in Safari and Chrome, a TextEdit document, and VS Code, press ⌥⎋. The reading starts
  at the paragraph on screen and skips the menus.
- [ ] Perf: time from ⌥⎋ to blocks on `chrome-wikipedia-otter`, live, 5 runs each side. Fails above trunk + 30 ms,
  because a snapshot now reads the tree up front.

### C4 · Files and reading positions in Rust (merged)

- [ ] Waits for: C1
- [ ] Files: `core/text/src/{epub,pdf,positions}/**`, `core/ffi`, `mac/Sources/TextGrab/{EPUB,PDF,PDFText,Positions,OCR}.swift`,
  matching tests
- [ ] Change: EPUB reading, PDF paragraphs from lines, and saved positions in Rust. Getting the lines out of a PDF
  stays with PDFKit on Mac for now.
- [ ] Result: opening a book continues where the owner stopped, after the cover and contents.
- [ ] Unit: `EPUBTests`, `PDFTests`, `PositionTests`, and the five PDF pages.
- [ ] Live: drop an EPUB and a PDF on Berang's window, read, quit, reopen; both resume at the saved paragraph.
- [ ] Perf: time to stage a 300-page PDF and a 1 MB EPUB, 5 runs; fails at 20% slower.

### C5 · Shortcut rules in Rust (merged)

- [ ] Waits for: C1
- [ ] Files: `core/text/src/keys/**`, `core/ffi`, `mac/Sources/Keys/**` (deleted), `mac/Tests/KeysTests/**`,
  `mac/Sources/Berang/{Shortcuts,Hotkey,MenuBar}.swift`
- [ ] Change: `KeyCombo` and the refusal rules move to Rust, with a list of system shortcuts for each system.
- [ ] Result: Settings refuses ⌘C and explains why, as before.
- [ ] Unit: `RefusalTests`, plus the Windows and Linux system lists.
- [ ] Live: record ⌘C, ⌥⎋ used twice, and a key with no modifier; each is refused with today's message.
- [ ] Perf: none; no runtime path changes.

### C6 · Phonon through the core

- [ ] Waits for: C1
- [ ] Files: `core/voice/src/phonon.rs`, `core/voice/src/install.rs`, `core/ffi`, `mac/Sources/Berang/{Voice,Engine}.swift`,
  `mac/Package.swift` (drops `xn-ptts`), `README.md` (privacy and uninstall), `model/Update.tla` if downloads change
- [ ] Change: Phonon runs through the `ptts` crate on the CPU. The download moves to Rust and keeps Update.tla's rule:
  a download cut short never looks installed.
- [ ] Result: Phonon voices read as before.
- [ ] Unit: install-interrupt tests; a sentence produces audio at 24 kHz.
- [ ] Live: delete Phonon, download it from the Voices page, quit halfway once, and confirm it isn't shown as
  installed. Then download it fully and read a page.
- [ ] Perf: P1's Phonon row. Fails if first sound goes above 0.05 s or work per second of speech above 0.08 s.
- [ ] Owner review: listen to three voices.

### C7 · Kitten through the core

- [ ] Waits for: C1, C2, P3
- [ ] Files: `core/voice/src/kitten/**`, `core/text/src/heteronyms/**`, `core/ffi`, `mac/Sources/Kitten/**`
  (deleted), `mac/Sources/Heteronyms/**` (deleted), `mac/Sources/Berang/KittenVoice.swift`, `mac/Package.swift`
  (drops MLX and `mlx-audio-swift`), `bench/sounds/run.sh`
- [ ] Change: P3's Kitten, made production-ready.
- [ ] Result: Kitten voices sound as before. Berang no longer depends on MLX.
- [ ] Unit: `HeteronymsTests`; `bench/sounds` at least the Swift scores.
- [ ] Live: read 500 words with Eleanor at 1× and 3×, with no gaps.
- [ ] Perf: first sound under 0.33 s, work per second of speech under 0.33 s, and memory under today's 1172 MB.
- [ ] Owner review: listen to `bench/listen` built from both versions.

### C8 · Pocket through the core

- [ ] Waits for: C1
- [ ] Files: `core/voice/src/pocket/**`, `core/ffi`, `mac/Sources/Berang/Pocket.swift`
- [ ] Change: Pocket on ONNX Runtime (reference: PocketTTS.cpp) or candle, whichever passes the perf box.
- [ ] Result: Pocket keeps up at 3×, which it doesn't today.
- [ ] Unit: a sentence produces audio; voices load from their embeddings.
- [ ] Live: read 500 words with Alba at 3×, with no stall.
- [ ] Perf: work per second of speech under 0.33 s. Trunk is 0.36 s on the GPU and 0.235 s on PyTorch CPU.
- [ ] Owner review: listen to three voices.

### C9 · Audio out in Rust

- [ ] Waits for: C1
- [ ] Files: `core/voice/src/audio.rs`, `core/ffi`, `mac/Sources/Berang/AudioOut.swift` (deleted), `Player.swift`
- [ ] Change: playback through `cpal`, with a time-stretch library for speed without pitch change. It reports the
  sample being heard, including device latency, as `AudioOut.position` does.
- [ ] Result: speed changes sound as before. The highlight stays on the word being heard.
- [ ] Unit: the timeline counts voice samples across pause, resume, stop, and speed changes.
- [ ] Live: read at 1×, 2×, and 3×; switch to AirPods mid-sentence; the highlight stays on the spoken word.
- [ ] Perf: highlight drift from `bench/release/check.sh` at 1× and 3×. Fails at 10% worse.
- [ ] Owner review: listen at 0.5×, 1×, and 3×.

### C10 · Player state machine in Rust

- [ ] Waits for: C2 to C9
- [ ] Files: `core/session/**`, `core/ffi`, `mac/Sources/Berang/Player.swift` (becomes a thin observer), `Tips.swift`,
  `model/{Player,Warm,Jump}.tla` (doc comments name the Rust code)
- [ ] Change: requests, states, keep-ready, jumping to a selection, and staged files move to Rust, as Player.tla,
  Warm.tla, and Jump.tla describe them. Swift renders the state and forwards requests.
- [ ] Result: Berang behaves as before.
- [ ] Unit: the TLC models pass unchanged. A test replays each model safeguard's counterexample against the Rust
  state machine.
- [ ] Live: the whole "Use Berang" table in README.md, row by row.
- [ ] Perf: the shared perf box.
- [ ] Owner review: one day of daily use.

---

## Phase 2: the GPUI app

Developed and tested on the Mac. Each PR follows `Theme.swift`'s
colors and fonts as GPUI theme tokens, and AGENTS.md's motion rules, including Reduce Motion.

### G1 · Window, voices, settings

- [ ] Waits for: C10, P2
- [ ] Files: `app/**` (window, Voices page, Settings, file drop), `core/session`
- [ ] Change: the GPUI version of Berang's window.
- [ ] Result: on every system, the owner can pick a voice, hear its preview, download it, and read typed text.
- [ ] Unit: view tests on GPUI's test platform.
- [ ] Live, on each system: open the window, preview two voices, download Kitten, and read typed text. Pass when every
  button is reachable with the screen reader.
- [ ] Perf: window open under 150 ms; idle CPU under 1%.
- [ ] Owner review: the whole window.

### G2 · Floating player and tips

- [ ] Waits for: G1
- [ ] Files: `app/src/player/**`, `app/src/tips.rs`
- [ ] Change: the player at the screen edge, its hover controls, the speed panel, and tips. Placement keeps Place.tla's
  rules.
- [ ] Result: the player looks and behaves like today's Mac player.
- [ ] Unit: placement against Place.tla's cases.
- [ ] Live: drag the player to each side, unplug a display, and reconnect it; the player returns to the saved spot.
- [ ] Perf: hover-to-expanded under 100 ms.
- [ ] Owner review: side by side with the Swift player.

### G3 · Tray menu and shortcuts (Mac merged; Windows paused)

- [ ] Waits for: G1, C5
- [ ] Files: `app/src/tray.rs`, `app/src/shortcuts.rs`, `app/src/platform/macos/{hotkey,shortcuts}.rs`,
  `app/src/main_window/shortcuts.rs`
- [ ] Change: the menu bar or tray menu, and registering shortcuts in the order Shortcuts.tla requires. On the Mac they are
  Carbon hot keys, as in the Swift app, with the keyboard watcher while you record. Selecting text and pressing the read
  shortcut while reading jumps there, as Jump.tla requires. Windows registers none until W2.
- [ ] Result: the tray menu works on every system. On the Mac, ⌥⎋ reads from any app, Settings changes the four shortcuts,
  and the tray shows the read shortcut beside Read.
- [ ] Unit: the SafeOrder and Release safeguards, replayed against the Rust code.
- [ ] Live: change the shortcut while another app holds the new keys; the old one keeps working.
- [ ] Perf: none.

### G4 · Highlight overlay

- [ ] Waits for: G2
- [ ] Files: `app/src/highlight.rs`, `app/src/platform/*/overlay.rs`
- [ ] Change: the sentence and word highlight, drawn in a transparent window that clicks pass through. It follows the
  voice without easing, as `Highlight.draw` does today.
- [ ] Result: the highlight follows the voice word by word.
- [ ] Unit: line shapes from `lineShape`'s cases.
- [ ] Live: while reading, click a link under the highlight; the click reaches the page.
- [ ] Perf: from a word starting to it being highlighted, under one frame on average, in `bench/release/check.sh`.
- [ ] Owner review: side by side with the Swift highlight.

---

## Phase 3: Windows 11

### W1 · Read other apps (merged, alpha)

- [ ] Waits for: C3, G1
- [ ] Files: `app/src/platform/windows/grab.rs`, `core/text/tests/pages/windows-*`
- [ ] Change: UI Automation's tree, mapped to the neutral roles. Selection and the paragraph on screen come from
  `TextPattern`.
- [ ] Result: Berang reads Edge, Chrome, Word, and Notepad.
- [ ] Unit: new saved pages from Edge, Chrome, Word, and Notepad, each with its expected `.md`.
- [ ] Live: on a Wikipedia article in Edge, press the shortcut. Pass when the reading skips the menus and starts at the
  paragraph on screen.
- [ ] Perf: shortcut to first word under 500 ms on the Windows VM.

### W2 · Shortcuts

- [ ] Waits for: G3
- [ ] Files: `app/src/platform/windows/hotkey.rs`
- [ ] Change: `RegisterHotKey` through `global-hotkey`, with Windows' system shortcuts in the refusal list.
- [ ] Result: shortcut changes behave as Shortcuts.tla requires.
- [ ] Unit: the refusal list.
- [ ] Live: record Win+L and Ctrl+C; both are refused with a reason.
- [ ] Perf: none.
- [ ] Owner review: default keys.

### W3 · Highlight (built; Live check left for the owner)

- [ ] Waits for: W1, G4
- [x] Files: `app/src/platform/windows/{geometry,overlay,pixels}.rs`, `model/Highlight.tla`
- [x] Change: word rectangles from `TextPattern.GetBoundingRectangles`, asked on a worker thread so the page's app
  can't stall drawing. The overlay is a topmost, click-through, no-activate layered window placed in physical
  pixels, so mixed-DPI displays work. The page tracker moved from the Mac's geometry into `ax/layout.rs`, and both
  use it.
- [ ] Result: the highlight lands on the spoken word in Edge and Word.
- [x] Unit: pixel rectangles, window placement on negative and fractional coordinates, DPI scaling of the marks, and
  the tracker's scroll cases. Highlight.tla checks the worker's stale answers.
- [ ] Live: read 500 words in Edge while scrolling; the highlight follows the page.
- [ ] Perf: drift as in G4.
- [ ] Owner review: yes.

### W4 · Screen area and images

- [ ] Waits for: G1
- [x] Files: `app/src/platform/windows/{capture,ocr}.rs`
- [x] Change: area selection, a GDI copy of the screen in place of Windows.Graphics.Capture, and Windows.Media.Ocr.
  GDI is a few dozen lines and the picker cuts from its own copy, so it is never in the picture. Windows.Graphics.Capture
  needs a Direct3D device and a copy back per display, to give the same pixels.
- [x] Result: reading a screen area or an image works. Unproven until the Live check.
- [x] Unit: OCR on the images in `OCRTests`, with the same expected text. A runner with no OCR language skips them and
  says so in the job summary.
- [ ] Live: drag over a scanned page in a PDF viewer; Berang reads it in order. Left for the owner.
- [ ] Perf: drag-to-first-word under 1.5 s for a full page. Left for the owner; the log has the picture and OCR times.

### W5 · Installer and updates (built; Live check and owner review left for the owner)

- [ ] Waits for: W1 to W4
- [x] Files: `.github/workflows/{release,ci}.yml`, `app/packaging/{appcast.py,test_appcast.py,sparkle-check.m,fixtures/**}`,
  `app/packaging/windows/**`, `app/src/platform/windows/updater.rs`, `app/src/main_window/system_settings.rs`,
  `install.ps1`, `model/{Update.tla,Update.cfg,UpdateWindows.cfg}`, `README.md`
- [x] Change: an unsigned per-user installer made with Inno Setup (one script, no administrator, a Start menu entry, an
  uninstaller, and WinSparkle can run it), updates through WinSparkle from the Mac's `appcast.xml`, and
  `install.ps1` for PowerShell. The installer puts the program in `%LOCALAPPDATA%\Programs\Berang` and Berang keeps its
  data in `%LOCALAPPDATA%\Berang`, so an update or an uninstall leaves settings and positions. The feed names each
  item's system (`sparkle:os`), because WinSparkle takes an item with no name for its own. Update.tla gained
  `SkipOtherOs` and a Windows config. Releasing still publishes the Swift app on the Mac (M3).
- [ ] Result: a release tag publishes the Windows build next to the Mac one. Built and checked on a pull request and a
  manual run; no tag has been pushed.
- [x] Unit: the appcast lists both builds, and the real Sparkle and the real WinSparkle each take their own item
  (`test_appcast.py`, `sparkle-check.m`, `check-feed.ps1`). The Windows job installs, updates over, and uninstalls the
  installer silently and checks the folders and the saved settings.
- [ ] Live: install an old build, publish a test release, and update. Settings and positions stay. Left for the owner;
  README's Windows paragraph describes how to update without publishing.
- [ ] Perf: none.
- [ ] Owner review: install experience, including the SmartScreen warning. Left for the owner.

---

## Phase 4: Linux on Wayland

### L1 · Read other apps (merged)

- [ ] Waits for: C3, G1
- [ ] Files: `app/src/platform/linux/grab.rs`, `core/text/tests/pages/linux-*`
- [ ] Change: AT-SPI through the `atspi` crate, mapped to the neutral roles. Berang marks itself as an assistive
  technology on the accessibility bus, so Chrome and Electron apps build their trees.
- [ ] Result: Berang reads Chromium (Omarchy's browser), Firefox, LibreOffice, and a GTK text editor.
- [ ] Unit: new saved pages from each, with their `.md`.
- [ ] Live: on Omarchy, a Wikipedia article in Chromium; the same pass as W1.
- [ ] Perf: shortcut to first word under 500 ms. Also rerun `bench/gpu_vs_cpu.py`'s CPU side on this machine: the
  first voice numbers from a non-Apple CPU.

### L2 · Shortcuts through the desktop portal

- [ ] Waits for: L3
- [ ] Files: `app/src/platform/linux/`, `model/`, `ci.yml`, `docs/linux-reading.md`
- [ ] Change: register Read with the GlobalShortcuts portal. Offer a Hyprland bind to `berang-app --read` when
  the portal is unavailable.
- [ ] Result: press the shortcut to read the app in front. Press again to stop.
- [ ] Unit: TLC passes with the safeguards on and finds a broken rule with each safeguard off.
- [ ] Live: use the shortcut in Chromium on Omarchy and confirm where it starts and that a second press stops it.

### L3 · Player placement and highlight on Hyprland

- [ ] Waits for: L1
- [ ] Files: `app/src/platform/linux/{layer,geometry}.rs`, `model/Place.tla`
- [ ] Change: on desktops with layer-shell (Hyprland, KDE, Sway), the player and highlight are layer-shell windows on
  the overlay layer, which Hyprland doesn't tile. Without layer-shell (GNOME), the player is a normal window and there
  is no highlight; Place.tla gains a constant for a desktop that places windows itself.
- [ ] Result: on Omarchy, Berang works as it does on the Mac, across workspaces and monitors.
- [ ] Unit: TLC passes the updated Place.tla.
- [ ] Live: on Omarchy, as in G2 and G4, plus switching workspaces while reading; the player stays at its spot and
  the highlight stays on the page being read.
- [ ] Perf: as in G4.
- [ ] Owner review: the player on Omarchy.

### L4 · Screen area and images

- [ ] Waits for: L2
- [ ] Files: `app/src/platform/linux/{capture,ocr}.rs`
- [ ] Change: the Screenshot portal for the area, and the `ocrs` crate for recognizing text, downloaded with the
  first voice.
- [ ] Result: reading a screen area or an image works.
- [ ] Unit: OCR on the images in `OCRTests`, within 2% word errors of Vision.
- [ ] Live: as in W4, on Omarchy.
- [ ] Perf: as in W4.

### L5 · AUR package

- [ ] Waits for: L4
- [ ] Files: `packaging/aur/`, `README.md`
- [ ] Change: package Berang for Arch and Omarchy through the AUR.
- [ ] Result: install and update Berang through pacman and AUR helpers.
- [ ] Live: install on Omarchy, start Berang from the launcher, and read a page.
- [ ] Owner review: install experience.

---

## Phase 5: the Mac on GPUI

### M1 · Mac adapters in Rust

Slices done (`app/src/platform/{ax,macos}`): reading other apps through AX, with the start rules and real
highlight rectangles; screen areas (`screencapture`) and image files through Vision; PDFs and images that Preview
shows from a file (PDFKit, Vision); apps that draw their text (ScreenCaptureKit, Vision); Open File reads PDFs
through PDFKit; the permission guide (`app/src/guide.rs`, `app/src/platform/guide.rs`), with Permission.tla's rules
and a new one for a window that opens late; the global shortcuts, their Settings, and the jump to a selection
(`app/src/shortcuts.rs`, `platform/macos/{hotkey,shortcuts}.rs`, G3); updates through Sparkle
(`app/src/platform/macos/updater.rs`), with the tray's Update to item and dot, and `app/packaging/macos/build-app.sh`,
which builds the bundle M3 releases, with ONNX Runtime bundled beside Sparkle. Left for a later slice: Books files.

- [ ] Waits for: G1 to G4
- [ ] Files: `app/src/platform/mac/**` (AX through `objc2-application-services`, Vision and ScreenCaptureKit through
  `objc2`, PDFKit, the permission guide, Sparkle through `objc2`)
- [ ] Change: everything the Swift app does on the Mac, in the GPUI app. The permission guide keeps Permission.tla's
  rules.
- [ ] Result: the GPUI app runs on the Mac with the same bundle ID and settings.
- [ ] Unit: the 29 Mac saved pages through the Rust AX snapshot.
- [ ] Live: the AGENTS.md test procedure on a fresh user account, permissions included.
- [ ] Perf: the shared perf box against the Swift app.

### M2 · Mac parity check

- [ ] Waits for: M1
- [ ] Files: `docs/mac-parity.md`
- [ ] Change: none to code. Every README row in "Use Berang" and "What Berang reads", run on both apps.
- [ ] Result: a table with pass or fail per row.
- [ ] Owner review: go or no-go for M3. A no-go keeps the Swift app shipping on the Rust core.

### M3 · Retire the Swift app

- [x] Waits for: M2
- [ ] Files: `mac/` (deleted), `core/ffi` (deleted), `ci.yml`, `release.yml`, `install.sh`, `README.md`, `AGENTS.md`
  - [x] Done: `.github/workflows/{release,ci}.yml`, `app/packaging/macos/{build-app,check-bundle}.sh`,
    `app/packaging/{appcast.py,test_appcast.py}`, `app/src/{data.rs,platform/macos/mod.rs}`,
    `core/voice/src/phonon.rs`, `model/Update.*`, `README.md`. `install.sh` needed no change: it checks the same
    certificate.
  - [ ] Left until the owner has run the GPUI release: delete `mac/` and `core/ffi`, and take Swift out of `ci.yml` and
    `AGENTS.md`. `mac/App` still holds the Info.plist, entitlements, brand, and previews the GPUI app builds from.
- [x] Change: the GPUI app becomes the Mac release, updating existing installs through Sparkle. A `vX.Y.Z` tag builds
  it with `app/packaging/macos/build-app.sh`, signs it with the Berang certificate, checks it with `check-bundle.sh`
  (designated requirement, Info.plist, entitlements, Sparkle and ONNX Runtime in the bundle), and refuses a build or
  version that isn't above the live feed's. The same bundle ID, update key, feed URL, and `sparkle:os="macos"` item.
- [x] Result: one release pipeline that ships the GPUI app on the Mac. One codebase for all three systems waits for the
  Swift source's deletion.
- [x] Unit: `test_appcast.py` covers the release's newer-than-live check, TLC covers `CheckLegacyBundle`, and
  `core/voice` tests that a Core ML Phonon bundle is offered whole and not when a file is short.
- [x] Live, without the owner's install (throwaway bundle ID and update key, in `/tmp`): an old Swift 0.1.15 build
  downloaded the GPUI build from a local signed feed, Sparkle replaced it when the old build quit, and the new build
  started and took the Swift app's saved voice, speed, Keep voice ready time, shortcut, tips, and reading positions.
  The real Core ML Phonon voice from the owner's Mac spoke through `InstalledPhonon`. Not run: Accessibility and Screen
  Recording carry-over (the designated requirement is identical, but a grant belongs to the installed bundle ID), Open
  at login (the same `SMAppService.mainApp` in both apps), and the owner's own install.
- [ ] Live, by the owner: update the installed Swift Berang to the GPUI release. Positions, speed, shortcuts, voices,
  and permissions stay.
- [ ] Perf: the shared perf box.
- [ ] Owner review: release.

---

## What stays unproven

- Whether a Rust Misaki matches the Swift one. P3 answers this.
- Whether GPUI's windows behave on all three systems. P2 answers this.
- CPU speed on ordinary Windows and Linux laptops. Everything above was measured on an M1. A slower x86 laptop could
  push Pocket past the 3× limit; L1 measures it on the owner's Omarchy machine.
- Which Electron apps expose their text after Berang registers on the accessibility bus.
- GNOME and KDE. The code supports them, but no one tests them live.
- Whether macOS keeps the Accessibility permission when M3 replaces the binary under the same bundle ID and
  certificate. M3's live check answers this.
