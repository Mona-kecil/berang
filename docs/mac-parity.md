# Mac parity check (M2)

Every row of README's "Use Berang" table and "What Berang reads" list, run on the installed Swift Berang
(`/Applications/Berang.app`, 0.1.15) and on the GPUI app built from `54f663e` with
`app/packaging/macos/build-app.sh`. No code changed.

Screenshots are in `/Users/monakecil/.t3/userdata/attachments/berang-m2/` (`swift-*.png`, `gpui-*.png`); the paths
below leave out that folder. Result column: **pass**, **fail**, **blocked** (needs a permission I may not change),
**not run** (reason given), **unverified** (ran, but I could not see the outcome).

## How it was run

- One app at a time, on a M-series Mac with the owner's settings saved first and restored after (`defaults export`
  diff was empty). The GPUI app keeps its own settings in `~/Library/Application Support/Berang/gpui-settings.json`
  and `gpui-positions.json`; it neither reads nor writes the Swift app's preferences. Both files were created by this
  run and deleted at the end.
- Test texts: a 1,500-word TextEdit file, Wikipedia in my own Safari window, Wikipedia and a PDF in a separate Chrome
  profile (started with `--force-renderer-accessibility`), a 3-page PDF with a running header and footer, an EPUB with
  a cover and contents, a PNG of text, and an isolated VS Code (`--user-data-dir`).
- Audio was muted, so "reads" means the player runs, the highlight moves, and the GPUI log shows `reading block N`.
  Swift has no log; its evidence is the player, its menu, and the highlight.
- Input was synthetic (System Events keys, CGEvent mouse). Rows that depend on pointer input say so.

## Use Berang

| # | To | What I did | Swift | GPUI | GPUI parity | Note |
|---|---|---|---|---|---|---|
| 1 | Start or pause reading | TextEdit in front, ⌥⎋, ⌥⎋, ⌥⎋ | Player appears at the right edge, highlights sentence and word, pauses, resumes (`swift-01`, `swift-02`) | Same: player at the right edge, sentence and word highlight, pause, resume (`gpui-01-read`, `gpui-02-pause`) | pass | The first press after launch took 8.2 s to capture in the GPUI log (`captured 18 blocks in 8235 ms`); Swift's player was reading within 3 s. GPUI also started at 1× (see 12) |
| 2 | Read from somewhere else | While reading, selected text at offset 5000 with `kAXSelectedTextRange`, ⌥⎋ | Jumps to the selection (`swift-05-composite`) | Log `jumped to the selection`, highlight on the selected sentence (`gpui-04-sel`) | pass | |
| 3 | Read part of the screen | ⌥⇧⎋ twice, and the tray's Read a Screen Area | No selection overlay appeared | `command ReadScreenArea`, no overlay | blocked | Needs Screen Recording; Berang had never asked (`askedScreenRecording` unset), and I did not grant it |
| 4a | Listen to a whole file: Choose a File, Read | EPUB, PDF, PNG, TXT through Choose a File (Swift: opened with `open -a`) | All four start; card says "Read aloud" (`swift-30`, `swift-33-*`) | All four start; card says "Read File" (`gpui-30`, `gpui-33-*`) | pass | Label differs |
| 4b | Open it with Berang | `open -a <app> test.epub` | Card appears with the file (`swift-30-epub`) | Nothing happens; the window stays on home (`gpui-30-epub`, no log line) | fail | Finder's Open With and double-click do nothing on GPUI |
| 4c | Drop it on Berang's window | Not run: no way to drag from Finder without touching the owner's windows | not run | not run | not run | |
| 5a | Skip | Hover, then Next paragraph and Previous paragraph | Next moves to a later paragraph, Previous to an earlier one (`swift-07-*`) | Log: `reading block 11`, then `reading block 10` (`gpui-10-*`) | pass | GPUI's player expanded only after a click; pointer movement alone did not expand it (see 5c) |
| 5b | Stop | Swift: player X, menu Stop. GPUI: tray Stop | Stops; X works (`swift-13`) | Tray Stop works (`gpui-31`); the player's X was not clicked | pass | |
| 5c | Drag the player to either side; it stays | Drag from the handle and the body, five tries, then stop and read again | Moved to the left edge on the second try, hangs 14 pt off the edge, `playerSpot` saved, still left after restart (`swift-11`, `swift-12`) | Did not move in five tries (`gpui-06-hover*`) | fail | Pointer hover did not expand the player either. The code polls the real pointer (`player/desktop/mod.rs`), so synthetic events may not count; re-check by hand |
| 6a | Click the speed in the player | Click the speed | Opens the speed panel with −, +, slider, 1× to 3×, and about N words a minute (`swift-08-click1x`) | Same panel (`gpui-07-speedpanel`) | pass | |
| 6b | Scroll over the player | Five scroll ticks up, then down | +1.5×, then back (`swift-08-scrollup`) | +1.5×, then back (`gpui-08-scrollup`) | pass | |
| 6c | ⌥⇧. and ⌥⇧, | One press each, then 7 and 30 presses | ±0.1×; stops at 0.5× and 3× (`swift-09-*`) | ±0.1×; stops at 0.5× and 3× (`gpui-08-*`, `gpui-09-min`) | pass | Swift shows `1,5×` (system decimal comma), GPUI `1.5×` |
| 7a | Hear and choose a voice | Open the voice card, search box, press a voice's play button | List with a check on the current voice; play shows a waveform (`swift-21-*`) | Same list; Alfie (Phonon) and Eleanor (Kitten) both play (`gpui-21-*`) | pass | |
| 7b | Type your own words below the list and click Read | Looked for it | No such box on the voices page | A "Type or paste text" box with Read Aloud sits on home, not under the list | not run | README describes neither app. Not exercised |
| 8 | Change a shortcut | Settings, click Read slower, press ⌘C, ⇧M, ⌥⇧⎋, ⌥⇧M; then restore | Refuses with "Every app uses ⌘C for Copy.", "Add ⌘, ⌥ or ⌃ to the key.", "Read a screen area already uses ⌥⇧⎋."; accepts ⌥⇧M (`swift-23-*`, `swift-24-*`) | Same three messages and same acceptance; adds Reset shortcuts (`gpui-24-*`) | pass | Swift only records while its own window is in front. GPUI also ran the area command when ⌥⇧⎋ was pressed during recording (log `shortcut Area`) |
| 9 | Quit | Menu bar item, Quit Berang | Quits (`terminate:`) | Quits; no Sparkle relaunch | pass | Tray items match; GPUI lists Stop before Read a Screen Area |

## Behavior in the paragraphs under the table

| # | Claim | What I did | Swift | GPUI | GPUI parity | Note |
|---|---|---|---|---|---|---|
| 10 | Reading starts at the selection, the clicked paragraph, or the first paragraph on screen | Selection (row 2); Chrome page scrolled down, no selection | Selection works; Chrome read from the visible text | Selection works; Chrome log `starting at 4 (Screen): "Etymology"`, the first block on screen | pass | Clicked paragraph: not run |
| 11 | Continues where you stopped; Start over | Read the EPUB, stop, open it again | Card: "Resume at 20%", Resume, Start over (`swift-32`) | Card: "Resume at 16%", Resume, Start over (`gpui-32-resume-card`) | pass | A web page I read before: not run. GPUI does not see the Swift app's saved positions |
| 12 | Remembers the speed, 0.5× to 3× | Changed speed, restarted | Saved in `speed` | Saved in `gpui-settings.json`; started at 1× although `speed` was 1.5 in the Swift preferences | fail | Speed, voice (Eleanor became Default), Keep voice ready (5 min became 1 min), positions, and tips do not carry over |
| 13 | The player shows about N words a minute | Opened the speed panel | `≈ 224 words/min` at 1.4× | `≈ 185 words/min` at 1×, `≈ 186` after a reset | pass | |
| 14 | Click the speed to go back to 1× | Clicked the big speed in the panel | Back to 1 | Back to 1.0 | pass | The click is on the panel's number, not the player's pill |
| 15 | Voice kept ready for 5 minutes, or as chosen under Keep voice ready | Looked at Settings | Pop-up "5 min" | Pop-up "1 min" | not run | The 5-minute wait was not run |
| 16 | One short tip at a time, gone after use, dismiss, or three readings | Cleared the tip counters, read | "To read from somewhere else, select it and press ⌥⎋" with a Dismiss button (`swift-50`) | A tip appeared on the first read after launch (player widened to 314 pt); after clearing the counters, none showed in 15 s | unverified | I did not capture the first GPUI tip's text |
| 17 | Refuses shortcuts for four reasons | Row 8 for three of them | ⌘C, no modifier, in use by Berang | The same three | pass | "macOS uses it" and "another app uses it": not run (would fire system shortcuts) |
| 18 | Faster and slower keys reach other apps when not reading | Not run | not run | not run | not run | |
| 19 | Updates once a day, menu shows Update to | Not run: I must not trigger updates | Settings has "Check for updates daily" and "Check now" | Settings has neither; at launch the log said `update found: 0.1.15` and Sparkle downloaded it | not run | Treated as a gap below, not scored |

## What Berang reads

| # | Reads | What I did | Swift | GPUI | GPUI parity | Note |
|---|---|---|---|---|---|---|
| 20 | Web pages in Safari | River Thames on Wikipedia | Reads the article, highlights sentence and word (`swift-40-safari`) | Same (`gpui-40-safari`); log starts at the title `River Thames` | pass | |
| 21 | Web pages in Chrome | River Severn on Wikipedia | Highlights the paragraph being read (`swift-41-chrome`) | Reads from the first block on screen, highlights (`gpui-41-chrome`) | pass | |
| 22 | Documents (TextEdit) | Rows 1 to 2 | pass | pass | pass | |
| 23a | PDFs in Preview | The 3-page PDF with header and footer | Reading starts; overlay blank in the captures (`swift-42-*`) | 12 blocks; first block begins at "The road north climbs…", the paragraph's second sentence (`gpui-42-preview-pdf`) | unverified | Without a Swift log I cannot tell whether the first sentence is skipped on both |
| 23b | PDFs in Safari | Same PDF in my Safari window | not run | 12 blocks starting at "In spring the water rises…" | unverified | Swift not run |
| 23c | PDFs in Chrome | Same PDF in my Chrome profile | not run | 12 blocks starting at "The road north climbs…" | unverified | Swift not run |
| 24 | Books and files from Open File | EPUB, PDF, PNG, TXT (row 4a) | Start | Start | pass | "Starts after the cover and contents": not verified on either |
| 25 | The page on screen in Apple Books | Not run: Books would need the owner's library | not run | not run | not run | |
| 26 | Images open in Preview | PNG of text in Preview | Reading starts, no permission prompt | `captured 2 blocks`, reads | pass | |
| 27 | VS Code, from the cursor, after ⇧⌥F1 | Isolated VS Code, ⇧⌥F1, ⌥⎋ | Reading starts; the editor was blank in my capture, so the text is unverified (`swift-43`) | `captured 18 blocks` (`gpui-43`) | pass | Cursor is not installed |
| 28 | Google Docs | Not run: needs a Google account | not run | not run | not run | |
| 29 | Apps that draw their own text (recognition) | ⌥⇧⎋ as in row 3 | blocked | blocked | blocked | Needs Screen Recording |
| 30 | Highlight kinds: paragraph in PDFs and Books, none in VS Code, Docs, recognized text | Looked at the overlay | PDF overlay blank in captures; VS Code showed an 846×18 pt overlay | PDF overlay blank in captures | unverified | |

## Count

39 rows: 22 pass, 3 fail (4b, 5c, 12), 2 blocked (3, 29), 7 not run (4c, 7b, 15, 18, 19, 25, 28), and 5 unverified
(16, 23a, 23b, 23c, 30). Only pass and fail are scored: 22 of 25.

## GPUI gaps, worst first for a daily user

1. **Nothing carries over from the installed app.** Voice (Eleanor becomes Default), speed (1.5× becomes 1×), Keep
   voice ready (5 min becomes 1 min), reading positions, shortcuts, and tips all start empty, in a separate file
   (rows 12 and 15). M3 promises these stay.
2. **Open With and double-click do nothing** (row 4b). Only Choose a File works.
3. **The player did not respond to pointer hover or drag in my runs** (row 5c). It expanded only after a click. If
   a real pointer shows the same, the player cannot be moved or skipped without clicking first.
4. **First read after launch is slow**: the log shows the capture finishing 8.2 s after the shortcut (row 1).
5. **Settings lacks Open at login, Check for updates daily, and Version with Check now** (row 19). The app still
   downloads updates on its own at launch.
6. **PDF text starts at the second sentence in Preview and Chrome** (rows 23a, 23c); Safari starts at the first.
   Needs a Swift log to confirm Swift does better.
7. **The accessibility tree is thin.** The main window exposes no buttons to the system (an empty group), and the
   player exposes only Play and Speed, where the Swift app labels every control.
8. **Recording a shortcut that Berang already uses also runs it** (log `shortcut Area`, row 8).
9. **Smaller differences**: no otter on home, window 380×640 pt against 380×672, "Read File" against "Read
   aloud", decimal point against the system's comma, Stop listed before Read a Screen Area in the tray menu, and a
   text box on home that Swift does not have.
10. **Not checked on either app, so not gaps yet**: Screen Recording features (rows 3, 29), Apple Books, Google Docs,
    drop onto the window, Keep voice ready timing, and the tips' text.

## After the follow-up (`app/mac-parity-settings`)

Gaps 1 and 5 are closed, and the smaller differences in gap 9 are fixed, except those listed here. The checks are unit
and view tests on GPUI's test platform; nothing was clicked or typed on a real Mac.

- **1. Nothing carries over**: the first launch takes the Swift app's voice, speed, Keep voice ready time, shortcuts,
  tips, player place, Screen Recording flag, and reading positions from the shared defaults domain
  (`app/src/data/carry_over.rs`, tested with a `defaults export` fixture). Files now save their position under their
  `file://` URL, as the Swift app does, so files and pages read before resume.
- **5. Settings**: Open at login, Check for updates daily, and Version with Check now (Update to X while one waits), in
  the Swift app's order.
- **9. Smaller differences**: "Read aloud" replaces "Read File"; speeds use the system's decimal separator; the window is
  380 × 672; the text box is gone from Home, and the otter peeks over the voice card. The tray menu now lists Stop before
  Read a Screen Area. The table above said the Swift app lists Area first; `MenuBar.swift` adds Read This Page, Stop,
  then Read a Screen Area, which is what GPUI now does. Keep voice ready starts at 5 minutes, as in the Swift app.

Still different: the Swift app speaks its sample line on the Voices page when you play your own voice, where GPUI plays
the voice's preview clip; Home has no setup checklist yet; gaps 2, 3, 4, 6, 7, and 8 are covered below.

## After the input and accessibility fixes

Gaps 2, 3, 4, 6, 7, and 8 above, rechecked on a debug build with `open` and no input (log lines carry milliseconds
since start):

- **Open With and double-click (gap 2, row 4b)** work: `open -a Berang.app file.txt` logs `open file …` and then
  `staged …`, for a cold launch and for a running app. The bundle's Info.plist already declared the types; the app
  ignored the event. `build-app.sh` now fails if the types are missing.
- **Player hover and drag (gap 3, row 5c)**: not a bug in the code. Hover starts at the first pointer movement (a view
  test pins it). The player decides when to collapse, and whether a drag has started, from the real pointer and button
  (`NSEvent.mouseLocation`, `pressedMouseButtons`), which a synthetic event may not set, so a synthetic event leaves
  the player expanded for 350 ms at most. A real pointer was not tried.
- **First read (gap 4, row 1)**: 1.4 to 1.7 s from the shortcut to the capture on four runs (1,500 to 2,400 words in
  TextEdit, plain and rich), of which 1.4 to 1.5 s is loading the voice, which Swift's shared core does first too, and
  20 to 170 ms is the Accessibility read. The 8.2 s did not come back. A voice load after a quiet minute is the cost
  that remains.
- **PDF start (gap 6, rows 23a, 23c)**: Preview on a recreated copy of the M2 PDF starts at block 0, the first
  paragraph. Block 1 in that PDF begins "The road north climbs…" because its paragraphs repeat the same sentences in
  turn, so the M2 note read a second paragraph as a second sentence. A window scrolled past the first paragraph's top
  starts at the next one, as in Swift. Chrome and Safari were not run.
- **Accessibility (gap 7)**: the main window's controls were all labelled; AccessKit answers the first query with an
  empty group and fills the tree on the next frame. The player's Previous, Next, Stop, and Start over existed only
  under the pointer; they now stay while assistive technology is connected.
- **Recording a shortcut (gap 8)**: Berang's own keys were not run while recording. `shortcut Area` was logged, and
  the press was offered as the new combination and refused ("already uses"). The log now says so, and a test pins it.
