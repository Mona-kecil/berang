# Berang on Windows and Linux: plan

## What changes

Berang moves to Rust. A Rust core takes over everything that isn't drawing windows: text cleanup, the page reader's
rules, files, voices, audio, and the player's state machine. The Swift Mac app switches to that core first, so Mac
users prove it in daily use. Then one GPUI app is built on the core and ships on Windows 11, then on Linux (Wayland).
Last, if GPUI holds up, the Mac also moves to the GPUI app and the Swift app is retired.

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

## Decisions still open

Shortcuts (G3, W2, L2) and updates (W5, L5) wait until the owner brings them back. The spikes leave both out.

- **Windows signing.** Without a code-signing certificate, SmartScreen warns on every download. Azure Trusted Signing
  costs about $10 a month. W5 needs the owner's choice.
- **Linux packaging.** An AUR package fits Omarchy and Arch. AppImage covers other distributions and can update
  itself. Flatpak's sandbox gets in the way of reading other apps. L5 needs the owner's choice.

## Linux target: Hyprland on Omarchy

The owner runs Omarchy, which is Arch Linux with the Hyprland desktop. Linux work targets it first, because it is the
only Linux desktop the owner can test on:

- Hyprland lets apps float windows over others (layer-shell), so the floating player and the highlight work as on the
  Mac.
- Omarchy ships `xdg-desktop-portal-hyprland`, so the shortcut and screen-area capture go through portals. Its bar
  has a tray.
- Hyprland shows no dialog for global shortcuts. An app registers named actions, and the user binds keys to them in
  the Hyprland config (`~/.config/hypr/bindings.lua` on Omarchy). Berang's Settings must work with that, not around it.

GNOME and KDE stay supported in code (a normal player window on GNOME, layer-shell on KDE), but nobody tests them live.
README says so until someone does.

## Test machines

Unit tests run on GitHub's macOS, Windows, and Ubuntu runners. Live checks need a desktop session: the owner's Mac, the
owner's Windows 11 machine, and the owner's Omarchy laptop. Every live check drives the app with the `cua-driver` skill, which works on all three, and
follows AGENTS.md's testing rules: save and restore settings, press keys only into a window you own, capture only
Berang's windows.

## Order: a thin working version first

The owner wants to use Berang on Linux and Windows early, so a thin version that reads the app in front aloud comes
before the rest of phase 1. One agent works through it at a time, in this order:

1. **C2** text cleanup in Rust, as below.
2. **C3** the page reader in Rust, as below.
3. **T3** Phonon and audio out in the core (`core/voice`): Phonon through the `ptts` crate and playback through `cpal`
   at 1×. A `berang` command reads a text file aloud, on the Mac and on Linux. The Mac app doesn't switch yet; C6 and
   C9 still do that.
4. **T4** a thin GPUI app (`app/`): a tray menu with Read and Quit, and P2's player with Play, Pause, and Close, reading
   through the core. A small read loop stands in for C10's state machine, which replaces it. Built for Linux,
   Windows, and the Mac (for development). Owner review.
5. **L1** on Omarchy: Read in the tray reads the app in front, starting with Chromium. Berang turns on the
   accessibility bus, which is off by default. Owner review.
6. **W1** on Windows, the same with UI Automation. Owner review.

Then the rest of the table below, in its order. Shortcuts and updates still wait for the owner.

## PRs in landing order

| Phase | PR | Title | Waits for | Review-gated |
|---|---|---|---|---|
| 0 | P1 | GPU-vs-CPU benchmark | trunk | |
| 0 | P2 | Spike: GPUI windows on three systems | trunk | yes |
| 0 | P3 | Spike: Kitten in Rust | trunk | yes |
| 1 | C1 | Rust workspace, linked into the Mac app | trunk | |
| 1 | C2 | Text cleanup in Rust | C1 | |
| 1 | C3 | Page reader in Rust | C1 | |
| 1 | C4 | Files and reading positions in Rust | C1 | |
| 1 | C5 | Shortcut rules in Rust | C1 | |
| 1 | C6 | Phonon through the core | C1 | yes |
| 1 | C7 | Kitten through the core | C1, C2, P3 | yes |
| 1 | C8 | Pocket through the core | C1 | yes |
| 1 | C9 | Audio out in Rust | C1 | yes |
| 1 | C10 | Player state machine in Rust | C2–C9 | yes |
| 2 | G1 | GPUI app: window, voices, settings | C10, P2 | yes |
| 2 | G2 | GPUI app: floating player and tips | G1 | yes |
| 2 | G3 | GPUI app: tray menu and shortcuts | G1, C5 | yes |
| 2 | G4 | GPUI app: highlight overlay | G2 | yes |
| 3 | W1 | Windows: read other apps | C3, G1 | |
| 3 | W2 | Windows: shortcuts | G3 | yes |
| 3 | W3 | Windows: highlight | W1, G4 | yes |
| 3 | W4 | Windows: screen area and images | G1 | |
| 3 | W5 | Windows: installer, signing, updates | W1–W4 | yes |
| 4 | L1 | Linux: read other apps | C3, G1 | |
| 4 | L2 | Linux: shortcuts through the desktop portal | G3 | yes |
| 4 | L3 | Linux: player placement and highlight on Hyprland | G2, G4, L1 | yes |
| 4 | L4 | Linux: screen area and images | G1 | |
| 4 | L5 | Linux: package and updates | L1–L4 | yes |
| 5 | M1 | Mac adapters in Rust | G1–G4 | |
| 5 | M2 | Mac parity check | M1 | yes |
| 5 | M3 | Retire the Swift app | M2 | yes |

### Dependency graph

```
trunk ─┬─ P1
       ├─ P2 ───────────────────────────────┐
       ├─ P3 ──────────────┐                │
       └─ C1 ─┬─ C2 ───────┼─ C7 ─┐         │
              ├─ C3 ─────────────┐│         │
              ├─ C4 ─────────────┤│         │
              ├─ C5 ─────────────┤│         │
              ├─ C6 ─────────────┤│         │
              ├─ C8 ─────────────┤│         │
              └─ C9 ─────────────┴┴─ C10 ───┴─ G1 ─┬─ G2 ─ G4
                                                   ├─ G3
                                                   ├─ W1..W5, L1..L5 (each per its row above)
                                                   └─ M1 ─ M2 ─ M3   (after G2, G3, G4)
```

P1, P2, P3, and C1 branch from trunk and are independent. C2 through C9 each branch from trunk after C1 and are
independent of each other, except C7, which needs C2 and P3. C10 needs all of C2 to C9. Windows and Linux PRs are
independent of each other, so W and L can run in parallel.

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

### C2 · Text cleanup in Rust

- [ ] Waits for: C1
- [ ] Files: `core/text/src/speakable/**`, `core/ffi`, `mac/Sources/Speakable/**` (deleted),
  `mac/Tests/SpeakableTests/**` (deleted), `mac/Sources/Berang/Player.swift`, `mac/Sources/berang-say/main.swift`,
  `mac/Package.swift`
- [ ] Change: `prepare` (chunks with source positions) and `wordStarts` in Rust.
- [ ] Result: Berang says "three point five million dollars" for `$3.5M` and highlights `$3.5M`.
- [ ] Unit: every case in `bench/clean/cases.json`, the same file `clean.py` passes. Port `SpeakableTests`.
- [ ] Live: read a page with money, dates, and a URL in Safari; the highlight lands on each source word.
- [ ] Perf: the shared perf box.

### C3 · Page reader in Rust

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

### C4 · Files and reading positions in Rust

- [ ] Waits for: C1
- [ ] Files: `core/text/src/{epub,pdf,positions}/**`, `core/ffi`, `mac/Sources/TextGrab/{EPUB,PDF,PDFText,Positions,OCR}.swift`,
  matching tests
- [ ] Change: EPUB reading, PDF paragraphs from lines, and saved positions in Rust. Getting the lines out of a PDF
  stays with PDFKit on Mac for now.
- [ ] Result: opening a book continues where the owner stopped, after the cover and contents.
- [ ] Unit: `EPUBTests`, `PDFTests`, `PositionTests`, and the five PDF pages.
- [ ] Live: drop an EPUB and a PDF on Berang's window, read, quit, reopen; both resume at the saved paragraph.
- [ ] Perf: time to stage a 300-page PDF and a 1 MB EPUB, 5 runs; fails at 20% slower.

### C5 · Shortcut rules in Rust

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

Developed and tested on the Mac, where the owner works, but shipped first on Windows. Each PR follows `Theme.swift`'s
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

### G3 · Tray menu and shortcuts

- [ ] Waits for: G1, C5
- [ ] Files: `app/src/tray.rs`, `app/src/shortcuts.rs`, `app/src/platform/*/hotkey.rs`
- [ ] Change: the menu bar or tray menu, and registering shortcuts in the order Shortcuts.tla requires.
- [ ] Result: the read shortcut starts reading from any app. ⌥⎋ stays on the Mac. Alt+Esc is taken on Windows,
  where it switches windows, so the owner picks the Windows and Linux default from two or three free combinations.
- [ ] Unit: the SafeOrder and Release safeguards, replayed against the Rust code.
- [ ] Live: change the shortcut while another app holds the new keys; the old one keeps working.
- [ ] Perf: none.
- [ ] Owner review: the default shortcut on Windows and Linux.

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

### W1 · Read other apps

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

### W3 · Highlight

- [ ] Waits for: W1, G4
- [ ] Files: `app/src/platform/windows/geometry.rs`
- [ ] Change: word rectangles from `TextPattern.GetBoundingRectangles`.
- [ ] Result: the highlight lands on the spoken word in Edge and Word.
- [ ] Unit: none beyond G4's.
- [ ] Live: read 500 words in Edge while scrolling; the highlight follows the page.
- [ ] Perf: drift as in G4.
- [ ] Owner review: yes.

### W4 · Screen area and images

- [ ] Waits for: G1
- [ ] Files: `app/src/platform/windows/{capture,ocr}.rs`
- [ ] Change: area selection, Windows.Graphics.Capture, and Windows.Media.Ocr.
- [ ] Result: reading a screen area or an image works.
- [ ] Unit: OCR on the images in `OCRTests`.
- [ ] Live: drag over a scanned page in a PDF viewer; Berang reads it in order.
- [ ] Perf: drag-to-first-word under 1.5 s for a full page.

### W5 · Installer, signing, updates

- [ ] Waits for: W1 to W4
- [ ] Files: `.github/workflows/release.yml`, `app/packaging/windows/**`, `install.ps1`, `README.md`, `site/public`
- [ ] Change: a signed installer, updates through WinSparkle from the same `appcast.xml`, and an install line for
  PowerShell.
- [ ] Result: a release tag publishes the Windows build next to the Mac one.
- [ ] Unit: the appcast lists both builds.
- [ ] Live: install an old build, publish a test release, and update. Settings and positions stay.
- [ ] Perf: none.
- [ ] Owner review: install experience; signing cost.

---

## Phase 4: Linux on Wayland

### L1 · Read other apps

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

- [ ] Waits for: G3
- [ ] Files: `app/src/platform/linux/hotkey.rs`, `model/Portal.tla`, `model/Portal.cfg`, `ci.yml`, `README.md`
- [ ] Change: on Wayland, Berang registers its actions (read, read an area, faster, slower) with the GlobalShortcuts
  portal. On Hyprland, the keys come from the user's config, so Settings shows the line to add to `bindings.lua` with
  a copy button, and marks an action as working once it has fired. GNOME and KDE show their own dialog instead. A new
  model covers what Shortcuts.tla doesn't: keys Berang doesn't choose, which can change or disappear while it runs.
  Faster and slower still act only while Berang reads.
- [ ] Result: on Omarchy, after the owner adds one line, the shortcut reads from any app.
- [ ] Unit: TLC passes `Portal.tla`, and finds a broken rule with each safeguard off.
- [ ] Live: on Omarchy, copy the line from Settings into `bindings.lua`, reload Hyprland, and press it in Chromium.
  Then remove the line and reload; Settings no longer shows it as working after the next press does nothing.
- [ ] Perf: none.
- [ ] Owner review: how Settings explains binding on Hyprland. Prototype two or three options first, per AGENTS.md.

### L3 · Player placement and highlight on Hyprland

- [ ] Waits for: G2, G4, L1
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

- [ ] Waits for: G1
- [ ] Files: `app/src/platform/linux/{capture,ocr}.rs`
- [ ] Change: the Screenshot portal for the area, and the `ocrs` crate for recognizing text, downloaded with the
  first voice.
- [ ] Result: reading a screen area or an image works.
- [ ] Unit: OCR on the images in `OCRTests`, within 2% word errors of Vision.
- [ ] Live: as in W4, on Omarchy.
- [ ] Perf: as in W4.

### L5 · Package and updates

- [ ] Waits for: L1 to L4
- [ ] Files: `app/packaging/linux/**`, `release.yml`, `install.sh`, `README.md`
- [ ] Change: the AUR package or AppImage the owner picks, updating through `appcast.xml` or the package manager.
- [ ] Result: a release tag publishes the Linux build.
- [ ] Unit: none.
- [ ] Live: install on Omarchy, update from an old build, and read a page.
- [ ] Perf: none.
- [ ] Owner review: install experience.

---

## Phase 5: the Mac on GPUI

### M1 · Mac adapters in Rust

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

- [ ] Waits for: M2
- [ ] Files: `mac/` (deleted), `core/ffi` (deleted), `ci.yml`, `release.yml`, `install.sh`, `README.md`, `AGENTS.md`
- [ ] Change: the GPUI app becomes the Mac release, updating existing installs through Sparkle.
- [ ] Result: one codebase for all three systems.
- [ ] Live: update an installed Swift Berang to the GPUI build. Positions, speed, shortcuts, voices, and permissions
  stay.
- [ ] Perf: the shared perf box.
- [ ] Owner review: release.

---

## What stays unproven

- Whether a Rust Misaki matches the Swift one. P3 answers this.
- Whether GPUI's windows behave on all three systems. P2 answers this.
- CPU speed on ordinary Windows and Linux laptops. Everything above was measured on an M1. A slower x86 laptop could
  push Pocket past the 3× limit; L1 measures it on the owner's Omarchy machine.
- Whether Chromium and Electron apps on Linux expose their text once Berang registers on the accessibility bus. L1
  answers this.
- GNOME and KDE. The code supports them, but no one tests them live.
- Whether macOS keeps the Accessibility permission when M3 replaces the binary under the same bundle ID and
  certificate. M3's live check answers this.
