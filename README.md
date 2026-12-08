# Berang

Berang reads aloud the page, document, or book in front of you on your Mac. The voice runs on the Mac itself, so nothing you read is sent to a server. It is free and open source.

## Install

The experimental Rust app reads other apps on Hyprland through AT-SPI. See [Linux reading](docs/linux-reading.md)
for its build steps, accessibility setup, and current limits. On Arch and Omarchy, see
[build and install the Arch package](packaging/aur/README.md).

You need a Mac with Apple silicon and macOS 15 or later. Open Terminal and run:

```sh
curl -fsSL https://raw.githubusercontent.com/Mona-kecil/berang/main/install.sh | sh
```

This puts Berang in your Applications folder and opens it. From version 0.1.2, Berang updates itself: see [Updates](#updates). To update an older version, run the same command again.

Prefer not to use Terminal? Download `Berang.zip` from the [latest release](https://github.com/Mona-kecil/berang/releases/latest), unzip it, and move Berang to Applications. Berang is not notarized by Apple, so the first time you open it, macOS says it can't. Go to System Settings > Privacy & Security and click Open Anyway.

### Windows (alpha)

You need 64-bit Windows 10 version 2004 or later. Open PowerShell and run:

```powershell
irm https://raw.githubusercontent.com/Mona-kecil/berang/main/install.ps1 | iex
```

This installs Berang for your user, adds it to the Start menu, and opens it. It asks for no administrator. To update an older version, run the same command again. To remove Berang, see [Uninstall](#uninstall).

You can also download `Berang-Setup.exe` from the [latest release](https://github.com/Mona-kecil/berang/releases/latest) and run it. Berang's Windows build is not signed, so Windows SmartScreen says it protected your PC. Choose **More info**, then **Run anyway**. The PowerShell command doesn't show this warning, because Windows warns only about files a browser downloaded.

## Get started

When Berang first opens, its window walks you through what it needs:

1. **Let me read other apps**: Accessibility, so Berang can read the text in other apps. Click Allow. Berang opens System Settings and floats a small guide beside it: switch Berang on. If Berang isn't in the list, drag the guide's icon into it. When it's on, Berang comes back to the front.
2. **Pick my voice.** Hear each one, then download its engine once: Kitten (32 MB, 10 voices), Phonon (75 MB, 38 voices), or Pocket (130 MB, 8 voices). Setup starts on Delia, a Phonon voice, so a new install downloads Phonon first. If you already have an engine, or chose a voice before, Berang keeps it.

Berang asks for Screen Recording the first time you read a screen area or an app that draws its own text, with the same guide. After you switch it on, choose Quit & Reopen when macOS offers it.

Then press ⌥⎋ (Option-Escape) on any page.

## Use Berang

Berang lives in the menu bar, as an otter peeking over the waterline. Its menu holds what must be quick; everything else is in its window, under Open Berang.

| To | Do this |
|---|---|
| Start or pause reading | Press ⌥⎋ in any app |
| Read from somewhere else on the page | While Berang reads, select text there and press ⌥⎋ |
| Read part of the screen | Press ⌥⇧⎋ (Option-Shift-Escape) and drag over it |
| Listen to a whole book or file | Drop it on Berang's window or open it with Berang, then click Read |
| Skip or stop | Point at the floating player, which shows while Berang reads at the edge of the screen. Drag it to either side; it stays there |
| Change the speed | Click the speed in the player, or scroll over the player. While Berang reads, ⌥⇧. reads faster and ⌥⇧, slower, by 0.1× |
| Hear and choose a voice | In Berang's window, click your voice. Select any voice to hear it, or type your own words below the list and click Read |
| Change a shortcut | In Berang's window, open Settings, click the shortcut, and press the new keys |
| Quit | Choose Quit Berang from the menu bar |

Reading starts at the text you selected, at the paragraph you clicked, or at the first paragraph on screen. On a page you read before, Berang continues where you stopped; Start over goes back to the top. Berang remembers the speed you choose, from 0.5× to 3×. Under the speed, the player shows about how many words a minute you hear, measured from what the voice has read. Click the speed there to go back to 1×.

After a reading, or while one is paused, Berang keeps the voice ready for 5 minutes, then lets it go so it uses little memory; the next reading, or play after the pause, then starts about half a second later. To change how long, or to keep the voice until you quit, open Settings and choose under Keep voice ready.

While you read, the player shows one short tip at a time: reading from somewhere else, changing the speed, moving the player, and pointing at it for more controls. A tip goes away once you use what it shows or dismiss it, and after three readings anyway.

### Shortcuts

Berang refuses a new shortcut, and says why, when:

- macOS or another app uses it;
- another Berang shortcut uses it;
- every app uses it for a command, like ⌘C for Copy;
- it has no ⌘, ⌥ or ⌃.

To see whether another app uses a key, Berang watches the keys you press while you record a shortcut, and only then. If another app later takes a key Berang uses, Berang can't tell; change the shortcut if it stops working.

Berang holds the faster and slower shortcuts only while it reads. The rest of the time, those keys reach the app you're in, where ⌥⇧. types ˘.

### Updates

Berang checks for a new version once a day. If it finds one while you work in another app, the menu bar icon shows a dot and the menu shows Update to, followed by the version. Choose it, then Install Update. Berang installs the update when you choose Install and Relaunch, or when you quit. Your voices, reading positions, and permissions stay.

Each update must be signed with Berang's update key and its certificate, or Berang refuses it.

On Windows, Berang checks once a day as well, and Settings has Check for updates daily and Check now. When it finds an update, Windows shows an update window instead of a dot on the icon. Choose Install update, and Berang closes, installs, and opens again. Your voices, reading positions, and settings stay: the program and your data are in separate folders. Each update must be signed with the same update key.

## What Berang reads

- **Web pages** in Safari and Chrome. Berang skips menus, sidebars, ads, buttons, code, figures, and reference lists, and highlights the sentence and word it is reading.
- **Documents** in apps such as TextEdit.
- **PDFs** in Preview, Safari, and Chrome, without headers, footers, or page numbers.
- **Books and files** from Open File: EPUB, PDF, image, and text files, read from start to end. A book starts after its cover and contents, and continues where you stopped.
- **The page on screen in Apple Books.**
- **Images** open in Preview, by recognizing their text.
- **VS Code and Cursor**, from the cursor. Turn on screen reader mode first with ⇧⌥F1.
- **Google Docs**, the whole document. Turn on screen reader support and braille support first, under Tools > Accessibility.
- **Apps that draw their own text**, such as web readers that show pages as images. Berang recognizes the text on screen. This needs Screen Recording access, as does ⌥⇧⎋. Berang asks the first time you need it.

In PDFs and Apple Books, Berang highlights the paragraph rather than the word. VS Code, Google Docs, and recognized text have no highlight.

## Chrome and Electron apps on Linux

On Linux, Chrome and apps built on it, such as T3 Code, show Berang only an empty window until they start with
`--force-renderer-accessibility`. Restarting them is not enough.

- **Chrome:** add a line `--force-renderer-accessibility` to `~/.config/chrome-flags.conf`. For Chromium, use
  `~/.config/chromium-flags.conf`. Quit Chrome completely and open it again.
- **Electron apps:** copy the app's `.desktop` file to `~/.local/share/applications/`, add
  `--force-renderer-accessibility` to its `Exec=` line, and open the app from its launcher again.

[Linux reading](docs/linux-reading.md#accessibility-on-omarchy) has the details.

## Privacy

Berang reads and speaks on your Mac. It uses the internet to download voice engines and check for updates.
Berang checks the files against known fingerprints. [Phonon model](https://huggingface.co/gradium/phonon-31m-en) · [Phonon voices](https://huggingface.co/gradium/phonon-voices) · [Kitten model](https://huggingface.co/KittenML/kitten-tts-2-nano) · [Kitten word lists](https://huggingface.co/beshkenadze/kitten-tts-g2p) · [Pocket model](https://huggingface.co/lookbe/pocket-tts-onnx) · [Pocket voice embeddings](https://huggingface.co/mlx-community/pocket-tts)

Berang checks for a new version once a day. The check sends nothing about you or your Mac. [Berang releases](https://github.com/Mona-kecil/berang/releases)

Berang asks for two permissions.

- **Accessibility**, to read the text of other apps, and to see which keys you press while you record a shortcut.
- **Screen Recording**, only if you use ⌥⇧⎋ or read an app that draws its own text. Berang recognizes the text on your Mac and keeps no images.

## Uninstall

Quit Berang from the menu bar, then delete:

- Berang from your Applications folder.
- The Phonon voice engine in `~/Library/Application Support/PhononTTS`. The CPU voice takes about 75 MB in `cpu-31m-en`. Earlier Core ML installs take about 300 MB in `models` and still work offline.
- The Kitten and Pocket voice engines, if you downloaded them, in `~/Library/Application Support/Berang`.
- Your reading positions, speed, and update settings, in `~/Library/Preferences/io.github.mona-kecil.berang.plist`.
- Downloaded updates and other caches, in `~/Library/Caches/io.github.mona-kecil.berang`.

You can also remove Berang from System Settings > Privacy & Security > Accessibility and Screen & System Audio Recording.

On Windows, quit Berang from the tray, then choose Settings > Apps > Installed apps > Berang > Uninstall. That removes the program and keeps your data, so a later install picks up where you stopped. To remove that too, delete `%LOCALAPPDATA%\Berang`: your voices, reading positions, and settings.

## What's next

Your own cloned voice, more languages, more settings, and an iPhone app are planned. See the [milestones](https://github.com/Mona-kecil/berang/milestones).

## For developers

### Build from source

Building needs Xcode and [rustup](https://rustup.rs).

```sh
mac/build-app.sh
open mac/build/Berang.app
```

`build-app.sh` signs the app with the Berang certificate if your keychain has it, or else your Developer ID or Apple Development certificate. Without one, it signs ad hoc, and macOS forgets the Accessibility permission on every rebuild. To publish a release, push a tag such as `v0.2.0`; the Release workflow builds Berang, signs it with the Berang certificate from the repository secrets, and attaches `Berang.zip` to the release. `install.sh` installs only a Berang signed with that certificate.

### Rust core

Berang is moving its logic into a Rust core in `core/`, so it can also run on Windows and Linux. The Mac app links the core as a static library, so the app stays one file. `core/build-apple.sh` builds it into `mac/Generated`, which git ignores, and `mac/build-app.sh` runs it first. Run it yourself before `swift test`. Test the core on any system with `cargo test` in `core/`. To hear Phonon read a text file on the CPU, run `cargo run --release -p berang-voice --bin berang -- file.txt` in `core/`. The first run downloads the voice, about 60 MB, and `--silent` skips the speakers. On Linux it needs ALSA's headers (`libasound2-dev`).

Pocket runs on the CPU through ONNX Runtime. It uses the INT8 export of Kyutai's Pocket TTS 100M under CC BY 4.0.
On upgrade, download Pocket again to get the CPU weights. Berang can reuse the verified voice embeddings from the
previous download. The streaming loop follows the reference implementation. [PocketTTS.cpp](https://github.com/VolgaGerm/PocketTTS.cpp)

To run the model-backed Rust tests on macOS, build `berang-say`, fetch ONNX Runtime with
`core/fetch-onnx-runtime.sh`, and set `ORT_DYLIB_PATH` to the resulting library. Run
`berang-say install-pocket /path/to/pocket`. In `core/`, run
`BERANG_POCKET_ROOT=/path/to/pocket cargo test -p berang-voice --test pocket -- --ignored`.

### GPUI app

Run `cargo run --locked -- --open` in `app/` to open the GPUI window
during development. Once Berang is running, choose **Open Berang** from the tray or menu bar.
The tray menu matches the Mac menu bar's: Read This Page (Pause or Resume while reading), Read a Screen Area, Stop, Update to (the Mac, while an update waits), Open Berang, and Quit Berang, with a line above them
saying what is being read.
Open a PDF, EPUB, or text file. Opening or dropping a file prepares it for reading. Select **Read aloud** to start.
The window is 380 × 672 points on the Mac, like the Swift app's, and speeds follow the system's decimal separator.

On the Mac, choose **Read** in the menu bar to read the app you were last in. The GPUI app reads it through the
Accessibility API (`app/src/platform/macos`) and starts at the selected text, the paragraph you clicked, or the first
paragraph on screen, as the Swift app does. It reads web pages in Safari and Chrome, TextEdit, and other apps that
expose their text. Choose **Read a Screen Area** in the menu bar and drag over text, or drop an image in Berang;
Vision recognizes the text, as in the Swift app. A screen area needs Screen Recording access, which Berang asks for
once. Apple Books files wait for a later slice. Without Accessibility access, a read opens System Settings at the
Accessibility pane and floats the permission guide beside it, as the Swift app does: switch Berang on, or drag the
guide's icon into the list if Berang isn't in it. The guide closes by itself once access is on, and Berang comes to
the front. The player's failure has an **Open Accessibility Settings** button that opens the guide again. In a debug
build, `--read-after SECONDS` reads the app in front after a delay, so a test can bring a window forward first.
Chrome answers the highlight's word queries with an empty rectangle, so there it marks the paragraph instead of the
sentence and word.

On Windows (alpha), choose **Read Screen Area** in the tray and drag over text, or open an image
(`app/src/platform/windows/{capture,ocr}.rs`). Berang copies the screen with GDI, dims it, and cuts the area you drag
from that copy, so the picker is never in the picture. A drag across displays works, at any scaling. Esc or a right click
cancels. Windows.Media.Ocr reads the picture in the languages Windows has installed, and Berang puts its lines in reading
order: columns one after another, a heading first. Windows has no Screen Recording switch, so there is no permission to
grant. If Windows has no text recognition language, Berang says where to add one (Settings > Time & language > Language &
region). The OCR tests run Windows.Media.Ocr on the Mac's `OCRTests` images, and say in the job summary when the runner
has no language and they skip.

On the Mac, the GPUI app updates itself through Sparkle, as the Swift app does (`app/src/platform/macos/updater.rs`).
It loads Sparkle.framework from `Contents/Frameworks` in the app bundle, so `cargo run` has no updater and logs
`updates off`. `app/packaging/macos/build-app.sh` builds `build/Berang.app` with Sparkle 2.10.1 and ONNX Runtime 1.32.0
(`core/fetch-onnx-runtime.sh`) in `Contents/Frameworks`, and signs both with the app. The app loads ONNX Runtime from
there unless `ORT_DYLIB_PATH` is set. It starts from the Swift app's `Info.plist`, so the bundle ID, `SUFeedURL`, and
`SUPublicEDKey` stay the same, and `check-bundle.sh` fails a build that differs from the Swift app in its designated
requirement, `Info.plist`, entitlements, or bundled libraries. The release workflow publishes this app as the Mac's zip,
and a Berang installed from the Swift app's releases updates to it through the same feed. The zip is signed with the
Berang certificate and not notarized, as the Swift app's was. To test an update without touching your installed
Berang's settings, build with
`TEST_BUNDLE_ID`, `TEST_FEED_URL`, and `TEST_PUBLIC_ED_KEY`, and serve a feed that `generate_appcast` signed with
that key. Put an older build of the Swift app, with the same three values in its `Info.plist` and `SUAutomaticallyUpdate`
set, in `/tmp`, start it, and it downloads and stages the update by itself; quit it and Sparkle replaces the bundle. In
a debug build, `--update-after SECONDS` chooses Update to after a delay.

On Windows (alpha), `app/packaging/windows/build-installer.ps1 -Version 0.2.0` builds `build/Berang-Setup.exe` with
[Inno Setup](https://jrsoftware.org/isinfo.php) 6. Inno Setup is one script (`berang.iss`) that makes a per-user
installer with a Start menu entry and an uninstaller, and WinSparkle knows how to run it, with no WiX toolchain or
packager to maintain. The installer asks for no administrator and puts the program in `%LOCALAPPDATA%\Programs\Berang`,
which an update replaces. Berang keeps its settings, positions, and voices in `%LOCALAPPDATA%\Berang`
(`app/src/data.rs`), which neither an update nor an uninstall touches. The program is built with a static C runtime, so
a clean Windows 11 needs nothing else. Nothing is signed. The build includes WinSparkle 0.9.4
(`app/packaging/windows/fetch-winsparkle.ps1` pins its checksum) beside the program.

Updates come from the same `appcast.xml` as the Mac's, through WinSparkle (`app/src/platform/windows/updater.rs`).
WinSparkle.dll is loaded from the program's folder, so `cargo run` has no updater and logs `updates off`. Berang looks
once an hour and asks the feed when the last check was more than a day ago, so Check for updates daily takes effect at
once. The setting lives in `gpui-settings.json`. WinSparkle's window shows what a check finds, and Install runs the
installer with `/SILENT /LAUNCH=1`, which opens Berang again afterward. The feed's items are told apart by
`sparkle:os`: Sparkle on the Mac skips an item for `windows-x64`, and WinSparkle takes an item with no `sparkle:os` for
its own, so `app/packaging/appcast.py mark-macos` names the Mac's. (WinSparkle also skips an item whose
`sparkle:minimumSystemVersion` is above Windows' 10.0, which the Mac's item always has, so the name is a second guard.)
`app/packaging/test_appcast.py` checks which item each system picks. In CI, `ci.yml`'s `updates` job asks the real Sparkle and the real WinSparkle, and the release workflow
asks them again about the real feed before it publishes. `BERANG_VERSION` sets the version a build reports. To try an
update without publishing, run the release workflow by hand twice (Actions > Release > Run workflow, with version
`0.0.1` and then `0.0.2`), install the first installer, serve the second one's `appcast.xml` and `Berang-Setup.exe`
from the machine, and start Berang with `BERANG_UPDATE_FEED` set to that feed's address. Berang still installs only an
installer that Berang's update key signed.

On the Mac, the first launch takes what the installed Swift app saved, once (`app/src/data/carry_over.rs`). Both apps
have the same bundle ID, so they share one defaults domain, and the GPUI app reads it with `defaults export`
(`app/src/platform/macos/swift_settings.rs`): the voice, speed, Keep voice ready time, shortcuts, tips learned and shown,
the player's place, whether Screen Recording was asked, and the reading positions. Files are keyed by their `file://`
URL, as the Swift app keys them, so a file or page you read before resumes where you stopped. A speed or voice already
saved in `gpui-settings.json` stays, and a page keeps the later of the two readings. Settings has Open at login
(`SMAppService`), Check for updates daily, and Version with Check now, in the Swift app's order. The import reads the
defaults domain of the running bundle, so a test build with `TEST_BUNDLE_ID` reads a domain you made for the test, not
the installed Berang's.

A Mac that updates from the Swift app keeps its voice. Phonon's Core ML files in `~/Library/Application Support/PhononTTS/models`
are used as they are, when every file named in `bundle.json` is whole (`core/voice/src/legacy_phonon.rs`), and a
downloaded CPU checkpoint, if there is one, takes their place. Kitten and Pocket were stored in MLX's format, which ONNX
Runtime can't read, so the first read with one of them downloads its ONNX model, reusing the voice and phonemizer files already on disk.

Kitten and Pocket need ONNX Runtime. A built app has it. Under `cargo run` on Apple silicon, run
`core/fetch-onnx-runtime.sh /tmp/berang-onnx` and set
`ORT_DYLIB_PATH=/tmp/berang-onnx/libonnxruntime.dylib` before launching. On Linux, the Arch package
depends on `onnxruntime` (`onnxruntime-cpu` or a GPU variant), which installs `/usr/lib/libonnxruntime.so`
so Kitten and Pocket work without `ORT_DYLIB_PATH`; under `cargo run` or on other distributions, install
ONNX Runtime or set `ORT_DYLIB_PATH` to `libonnxruntime.so`. On Windows, set `ORT_DYLIB_PATH` to the
installed CPU runtime library. Set `BERANG_DATA_DIR` to a temporary directory to try downloads with an
empty voice library.

### Player model

`core/session` owns playback requests, voice preparation, staged files, and reading progress. It sends events to the
frontend for permission checks, page capture, preview clips, and rendering. The Mac player receives those events on
the main actor. Reading progress comes from the audio device's clock on the Rust session thread.

`model/Player.tla` is a TLA+ model of the player: what each request does, step by step, while the voice downloads, loads, waits for an area, or reads. It has two engines, so it covers switching between them. TLC checks that Berang:

- never reads two things at once;
- never shows playing when nothing plays;
- keeps the highlight and saved position on what you hear;
- reads a request made while the voice gets ready, even if you choose a voice of another engine meanwhile;
- reads with the engine of the voice you chose;
- stages dropped or opened files in the window instead of speaking unprompted;
- keeps the player visible in a recognizing state while OCR runs on a screen area or drawn-text window.

With `Fixed = FALSE`, it checks choosing voices as it worked before, and TLC finds Berang asking one engine for another engine's voice. With `StageOnDrop = FALSE`, dropping a file speaks immediately and violates `NoAutoReadOnDrop`. With `ShowRecognizing = FALSE`, OCR runs with the player hidden and violates `FeedbackDuringOCR`. CI checks Player, Jump, and Warm with their safeguards on and flips each safeguard off in turn. The Rust tests in
`core/session/src/machine/tests.rs` replay those counterexamples against the same transitions used by the app. To run
TLC locally, see the command at the top of each model.

### Audio model

`model/Audio.tla` checks that the audio clock counts voice samples when the speaker plays them. Pausing keeps the
queue, changing speed leaves buffers already submitted to the device on their original clock, and rebuilding a
device starts from the sample last heard. Stop clears the clock and cancels a sender waiting for space.
TLC finds a counterexample with any of `KeepPaused`, `KeepVoiceTime`, `ReplayUnheard`, or `CancelSend` disabled
in `Audio.cfg`.

### Shortcut model

`model/Shortcuts.tla` models changing the shortcuts while other apps register and drop key combinations. macOS lets several apps register one combination and sends its presses to the latest, so the model includes that. TLC checks that:

- a failed change leaves a working shortcut working;
- Settings never shows a shortcut as working while Berang holds nothing for it;
- Berang holds the faster and slower shortcuts only while it reads;
- no two shortcuts share a combination;
- Berang never takes a combination that went to another app when you pressed it;
- recording never starts a reading or changes the speed.

With `SafeOrder = FALSE`, the change lets go of the old combination before registering the new one, and TLC finds a failed change losing the shortcut. With `Watch = FALSE`, Berang doesn't watch the keyboard while recording, and TLC finds it taking another app's combination. With `Release = FALSE`, a speed shortcut recorded while Berang doesn't read stays registered, and TLC finds Berang holding it with the player closed.

Two programs implement it: the Swift app's `Shortcuts.swift`, and the GPUI app's `app/src/shortcuts.rs` with Carbon hot keys in `app/src/platform/macos/hotkey.rs`. The GPUI app's tests replay each safeguard's counterexample: a change that fails keeps the old shortcut, a speed shortcut recorded while Berang doesn't read is let go of, and a press that never reaches Berang while you record is refused.

The check runs with read the page, read an area, and one speed shortcut, as the two speed shortcuts behave alike; it covers 5.6 million states in about a minute. To also check both speed shortcuts together, set `Always = {"page"}` and `WhileReading = {"faster", "slower"}` in `Shortcuts.cfg`.

[ReadShortcut.tla](model/ReadShortcut.tla) models the Omarchy shortcut and command socket. With
`Exclusive` off, two launches can listen at once. With `ReclaimStale` off, Berang cannot restart after a crash
leaves its socket on disk. With `FilterPortal` off, an unrelated portal action starts or stops reading.
With `StopOnSecondPress` off, a second press leaves reading active. A second launch sends an open request that shows
the main window; with `KeepReadingOnOpen` off, that request also starts or stops reading. CI checks the model with all
five safeguards on.
See [the Omarchy shortcut setup](docs/linux-reading.md#read-shortcut-on-omarchy).

### Read model

[`model/ReadApp.tla`](model/ReadApp.tla) models foreground changes during a read, the Windows tray taking focus,
and Close cancelling a pending read. Windows captures the target before the menu opens. Linux captures it at Read.
The worker uses that target and checks cancellation before speaking. TLC checks `SafeRead`.
Turning off `SnapshotTarget` reads the other window. Turning off `RespectCancel` speaks after Close.
Turning off `CaptureBeforeMenu` makes Windows record the tray as the target.

### Main window model

[`model/MainWindow.tla`](model/MainWindow.tla) covers repeated tray requests to open the window,
previews when leaving Voices, and foreground capture while a voice loads. TLC checks that only one
window opens, previews stop when leaving Voices, and each read uses its original target. CI turns
off `OneWindow`, `StopOnLeave`, and `TagCapture` in turn and checks the corresponding failure.

### Screen area model

[`model/ScreenArea.tla`](model/ScreenArea.tla) checks that playback starts only after an area is picked and
only for the current read request. CI turns off `RequireSelection` and `RequireCurrent` in turn and checks
the resulting failures. Player's `StageOnDrop` safeguard also covers images opened or dropped in the main window.
The OCR model files use the same verified checkpoint install as the voice files.

### Jump model

`model/Jump.tla` models reading from a selection while Berang reads: you select text and press ⌥⎋, while you also switch windows, follow links, and use the player. TLC checks that:

- reading moves only to text selected since reading started or last moved, so a press meant to pause pauses;
- reading moves only within the page being read, never to a selection in another window, tab, or a page a link opened;
- only the shortcut moves reading; a click or a selection alone never does.

The core's `jump` and the Mac's `app/src/platform/macos/geometry.rs` implement it: the page Berang copied is asked for its selection, and the session ignores one it has seen.

With `Remember = FALSE`, Berang forgets the selection it moved to, and TLC finds a press meant to pause moving reading back to it. With `AskReadPage = FALSE`, Berang asks the window in front, and TLC finds it moving reading to a selection made in another page.

### Highlight model

`model/Highlight.tla` models the reading highlight on Windows, where a worker thread asks UI Automation where the spoken word is and the answer reaches the drawing thread later, while the session moves on, hides the highlight, or begins another page, and you switch apps. TLC checks that:

- the highlight is never on a word measured against another page;
- nothing is drawn after the highlight is hidden or another page has begun;
- nothing is drawn over another app.

`app/src/highlight/mod.rs` and `app/src/platform/windows/geometry.rs` implement it. The worker answers only for the page it holds, the drawing thread draws an answer only for the word heard now, and the worker marks nothing while the page's app is behind another.

With `MatchPage = FALSE`, the worker measures a waiting word against the page it holds, and TLC finds the highlight on a word of another page. With `DropStale = FALSE`, every answer is drawn, and TLC finds a highlight after it was hidden. With `InFront = FALSE`, the worker marks the page while another app is in front, and TLC finds marks over that app.

### Keep-ready model

`model/Warm.tla` models how long the player keeps its voice loaded: readings, pauses, samples, and loads come and go while the timer from Keep voice ready runs and you change the setting. TLC checks that:

- a reading or a sample always has its voice loaded;
- with Always, Berang never lets the voice go.

With `Recheck = FALSE`, the timer lets the voice go without checking that nothing has happened since it was set, and TLC finds a reading losing its voice and Always letting it go. With `Reload = FALSE`, play after a long pause reads on without loading the voice again, and TLC finds a reading with no voice.

### Preload and parallel capture model

`model/Preload.tla` models background voice preloading at launch and running window capture in parallel with voice loading (`core/session/src/machine.rs`). Preloading keeps the player hidden while the chosen engine loads and lets a read adopt the in-flight load instead of restarting it. A window read that needs to load its voice captures the page at the same time and waits for whichever finishes second. Typed text or a dropped file that arrives during the load waits and plays when it finishes; a capture that comes back empty or fails ends only the read it belongs to. TLC checks that preloading never opens the player, that a loaded engine always matches the chosen engine, that playback always speaks the latest request's page with the chosen engine, and that a capture of a replaced read never changes the session. Disabling `PreloadKeepsIdle` opens loading UI during a background preload; disabling `CheckLoadEngine` lets a load for an earlier engine finish after switching engines; disabling `CheckCaptureId` or `DiscardStaleCapture` lets an earlier capture play for a later read; disabling `QueuedGetsNewId` lets the empty capture of a replaced read cancel the request that was waiting for the load.

### Placement model

`model/Place.tla` models where the floating player sits while displays connect and disconnect, also while the player is hidden or Berang is quit. The player rests against the left or right edge of a display; when you drop it, it slides to the nearer edge at the height you dropped it. A spot is a display, an edge, and a height. TLC checks that:

- a shown player is always on a display you have;
- the spot Berang keeps is always one you dragged the player to, never where macOS put it;
- whenever that spot's display is connected, a shown player is at your spot.

With `SaveOnAnyMove = TRUE`, Berang saves every move of the player, and TLC finds your spot replaced by where macOS put the player when you unplugged a display.

`PlaceLayer.cfg` checks the Linux overlay. The player stays on the active monitor, and the mark requires both a visible source and a word at the heard sample. `PlaceManaged.cfg` checks the normal-window fallback on desktops without layer-shell. With `FollowActiveOutput = FALSE`, the player can stay on the previous monitor. With `VerifyHighlight = FALSE`, a mark can survive when its source is hidden or layer-shell is unavailable.

`model/PlaceMemory.tla` checks how the GPUI player remembers a drop on each display. It prefers the last display you
chose and uses the primary display's right edge while that display is gone. TLC catches an automatic move being saved
with `SaveOnlyOnDrag = FALSE`, a missed return with `RestoreOnConnect = FALSE`, and a drop erasing another display's
spot with `KeepOtherSpots = FALSE`. Wayland compositors can choose the player's output separately.

`model/PlaceEvents.tla` checks how the Linux highlight learns where the source window is. Berang keeps what Hyprland
last said about the window, refreshes it when Hyprland's event socket announces a change, and never asks Hyprland on a
timer. TLC checks that a drawn highlight is on the window, that the word is shown whenever nothing is waiting, and that
Hyprland is asked only because something changed. Dragging a floating window announces nothing, so a frame that the app
reports differently from the cache makes Berang ask once. With `CheckFrame = FALSE` the highlight is drawn on the old
position, with `AskWhenStale = FALSE` a silent move hides the word for good, and with `EventsOnly = FALSE` Berang asks
Hyprland on a timer.

### Carry-over model

`model/CarryOver.tla` models the GPUI Mac app's first launch over the Swift app: the two apps share a defaults domain,
the Swift app saved a speed and a reading of a page, and the GPUI app may already hold its own choices and later
readings. A launch can crash between its two writes. TLC checks that the app takes the Swift app's speed when it has none
of its own, that a speed changes only when you choose it, that a page is never replaced by an earlier reading, and that
a mark that the settings were taken means the positions were merged. Disabling `KeepGpuiChoices` lets the import replace
a speed you chose. Disabling `MergeByDate` lets it replace a later reading. Disabling `MarkLast` lets a crash leave the
mark with the positions not merged. Update it with any change to `app/src/data/carry_over.rs`.

### Player tips model

`model/PlayerTips.tla` checks that GPUI shows tips that fit the reading, retires them when used or dismissed, and
shows each tip up to three times. Disabling `OwnTimer` lets an old timer clear a new tip. Disabling `HonorLearned`
shows a tip you've already learned, and disabling `CapShowings` lets it appear a fourth time.

### Permission model

`model/Permission.tla` models the guide that floats beside System Settings while you switch on Accessibility or Screen Recording: you click Allow, open and close System Settings, switch the permission on and off, and close the guide, while Berang checks once a second and looks for Settings' window many times a second. TLC checks that:

- after a check that finds Accessibility on, no guide asks for it;
- Berang comes to the front only after a grant you started from Berang, and at most once per grant;
- never more than one guide shows;
- a guide closes when System Settings has been gone for a moment, but waits longer until it has found Settings' window, and asking again while Settings is open finds it at once;
- a failure shown for lacking Accessibility clears when the check finds it on;
- a guide's window can take a moment to open, and one that opens for a guide that is gone or replaced never shows.

With `CloseOnGrant = FALSE`, the guide stays after the check sees access on, and TLC finds it still showing. With `FrontOnlyIfAsked = FALSE`, TLC finds Berang coming to the front for a switch you turned on yourself. With `ReplaceOldGuide = FALSE`, TLC finds two guides at once. With `WaitForLaunch = FALSE`, TLC finds the guide closing while Settings still opens. With `CloseWhenSettingsGone = FALSE`, TLC finds the guide staying after you close Settings. With `ObserveOnShow = FALSE`, TLC finds a guide shown while Settings is open that has not found its window. With `ClearOnGrant = FALSE`, TLC finds the player's failure outliving the check that found access on. With `DropStaleWindow = FALSE`, TLC finds a window opening for a guide that a newer ask replaced. Update it with any change to `PermissionGuide.swift` or `app/src/guide.rs`.

### Brand

`mac/App/Brand` holds the app icon, the menu bar icon, and the otter's poses. The otter was drawn with an image model, gpt-image-2.6-sunburst, from a written brief: a flat otter in deep teal, otter brown, cream, and one orange, with its natural face. The app icon is that artwork shaped into the macOS icon outline. The menu bar icon is a single-colour drawing traced into a PDF with potrace.

### Update model

`model/Update.tla` models updates through Sparkle alongside reading and voice engine downloads. Quitting or relaunching for an update can cut a download short. TLC checks that:

- an engine that looks installed is whole;
- only an update with both signatures intact replaces the app;
- no update installs an older build;
- only you stop the reading;
- the menu bar icon's dot and the menu's Update to item show only while an update waits for you to look at it;
- an update window opens over your work only when you asked for it or Berang is already the app in front.
- an update is a build for the system it runs on, so neither Sparkle nor WinSparkle takes the other's item from the
  shared feed.

With `KittenPublishWhole = FALSE` or `PocketPublishWhole = FALSE`, TLC reports the corresponding voice as ready
while its files are still being staged. Berang checks each file's size and SHA-256 before publishing the directory
with one rename.

With `PublishPhononAtomically = FALSE`, TLC finds an interrupted Phonon download that appears installed. With
`VerifyPhononDownload = FALSE`, it finds a corrupt Phonon checkpoint that appears installed. With
`SerializePhononInstall = FALSE`, a second installer can replace a staged file after verification. Rust holds a lock
while it downloads and checks the files and publishes the checkpoint with one rename.

With `ClearBadge = FALSE`, TLC finds the dot still showing after you opened the update. With `GentleReminders = FALSE`,
it finds a window opening over another app for a check Berang made on its own. With `SkipOtherOs = FALSE`, it finds a
genuinely signed build for the other system being installed. The Mac app starts over what the Swift app installed:
Phonon's Core ML bundle may be there whole, or cut short by an old build that copied it file by file. With
`CheckLegacyBundle = FALSE`, TLC finds the cut-short bundle shown as an installed voice; Berang compares each file's size
before it offers the bundle. `UpdateWindows.cfg` checks the same model with
`GentleReminders = FALSE`, since WinSparkle opens its window for a check Berang made on its own, and without that one
property. Update the model with any change to `Updater.swift`, `app/src/platform/macos/updater.rs`, or
`app/src/platform/windows/updater.rs`.

### Pocket stream model

`model/PocketStream.tla` checks the handoff between Pocket's latent generator and audio decoder. The generator can
queue one batch, and cancelling a read drops queued batches before the next read. With `BoundQueue = FALSE`, TLC finds
two batches waiting. With `DropOnCancel = FALSE`, TLC finds the previous read's audio playing after a restart.

### Releases

A `v*` tag makes the release workflow build, sign, and zip the app. It also writes `appcast.xml`, the feed Berang checks for updates, signed with the update key in the `SPARKLE_ED_KEY` secret. The key's public half is `SUPublicEDKey` in `mac/App/Info.plist`. Keep the private key: without it, Berang can't update itself to any later release.

The same tag also builds `Berang-Setup.exe`, the Windows installer, and adds its item to `appcast.xml`. Four jobs do
it: the Mac job builds and publishes as before, with its item named for the Mac and the feed signed again; the Windows job
builds the installer and runs it, updates over it, and uninstalls it silently; the feed job adds the Windows item,
signs the installer and the feed with the same key, and asks Sparkle which item it takes; the last job asks WinSparkle,
then uploads the installer and replaces the release's feed. If a Windows job fails, the release keeps the Mac's feed,
which offers Windows nothing. A pull request that changes the packaging, or a run started from the Actions tab, runs the
same jobs and keeps the files as workflow artifacts without publishing anything. To publish the Windows build of a tag
whose Windows jobs failed, re-run the failed jobs.

### Voice previews

`mac/App/Previews` holds a few seconds of each voice, so you can hear it before downloading its engine. `berang-say previews mac/App/Previews <Pocket's model folder> <Kitten's folder>` makes them again. The Phonon clips come from Phonon 31m by Gradium (Apache-2.0), the Kitten clips from Kitten TTS 2 nano by KittenML (Apache-2.0), and the Pocket clips from Pocket TTS by Kyutai (CC-BY-4.0).

`mac/App/Previews/voices.json` gives each voice's gender, accent and style, which the Voices window groups and labels them by. `python3 voice-profiles.py <Phonon's voices.jsonl> <Kitten's config.json>`, run in `mac`, writes it from what each source publishes: [Phonon's voice list](https://huggingface.co/gradium/phonon-voices), Kitten's config, and for Pocket the speaker notes of the datasets its voices were recorded for ([VCTK](https://datashare.ed.ac.uk/handle/10283/3443), [EARS](https://github.com/facebookresearch/ears_dataset)). Four Pocket voices have no published accent.

### Kitten in Rust

Kitten TTS 2 nano runs in `core/voice/src/kitten` using the official ONNX Runtime CPU library and KittenML's int8 model. `mac/build-app.sh` bundles and signs the runtime.

The first download after an update reuses Kitten's existing configuration, voices, and Misaki files when their checksums match. The ONNX checkpoint lives in `Kitten/onnx-2-nano-en`.

Kitten uses Misaki for phonemes and a small BART model for words outside the lexicons. An early clause can play while Kitten makes the rest of the sentence. `core/text/src/heteronyms` uses nearby words to settle pronunciations like "lives", past-tense "read", and the spelled-out "A" in "A T and T". Run `bench/sounds/run.sh [cases.tsv]` after installing Kitten to score its phonemes on `cases.tsv`, `held-out.tsv`, or `fresh.tsv`.

To synthesize with `berang-say`, run `core/fetch-onnx-runtime.sh /tmp/berang-onnx` and set `ORT_DYLIB_PATH` to `/tmp/berang-onnx/libonnxruntime.dylib`. Run `berang-say install-kitten` to install the model in the app's usual folder.

### Engine benchmark

`bench/` measures berang's three voices on an M1 MacBook Air (8 GB). 2 CPU threads stand in for an iPhone 13. Full table: [`bench/results/summary.md`](bench/results/summary.md). The three were picked from 11 local models and the macOS system voice; that comparison is in commit 30e6f5e.

| Model | Download | First audio | Generation time per second of audio | License |
|---|---|---|---|---|
| Phonon 31m | 62 MB | 0.02 s | 0.06 s | Apache-2.0 |
| Kitten 2 nano | 28 MB | 0.65 s | 0.12 s | Apache-2.0 |
| Pocket 100M | 215 MB | 0.07 s | 0.28 s | CC-BY-4.0 |

Medians of 3 runs at 2 threads. On plain prose, each voice's speech transcribes back with no word errors. On text with numbers, dates, and URLs, the error rate is 11–24% raw and 2–8% after `bench/clean/`.

Pocket 100M can clone a voice from about 10 seconds of audio. Its cloning weights are gated: accept the terms at [kyutai/pocket-tts](https://huggingface.co/kyutai/pocket-tts) and set `HF_TOKEN`.

#### Run the benchmark

Requires an Apple silicon Mac, [uv](https://docs.astral.sh/uv/), and ffmpeg. Setup puts about 6 GB of models and environments into `bench/`.

```sh
bench/setup.sh            # create environments and download models
bench/bench.sh            # about 10 minutes; writes bench/results/
python3 bench/report.py   # print the table
```

Before each release, run `bench/release/check.sh`; it measures time to first word, word errors on hard text, highlight drift, and memory, and `bench/release/README.md` keeps the results. To compare raw and cleaned text, run `python3 bench/clean/make_corpus.py`, then `bench/clean_bench.sh`. To score the pauses at joined words, commas and sentence ends, run `bench/pauses/run.sh`; `bench/pauses/README.md` keeps the results. To build a listening page with word highlighting, run `python3 bench/listen/build.py`; it writes `bench/listen/index.html`. The comparison from before the Rust voice migration is in [Mac app vs CPU, per voice](bench/results/gpu_vs_cpu.md).

### Text cleanup

Before text reaches the voice model, `bench/clean/clean.py` rewrites it into speakable form: money (rupiah and European amounts too), dates, times, ranges, fractions, phone numbers, units, versions, symbols, and abbreviations such as "Gov." become words, URLs become "link to example dot com", and footnotes, hashes, and markup are removed. Each spoken word keeps its position in the source text, so the reader can highlight the original `$3.5M` while saying "three point five million dollars". It uses only the Python standard library. The apps speak through a Rust port in `core/text`, and both versions are tested against the cases in `bench/clean/cases.json`.

```sh
python3 bench/clean/test_clean.py
echo 'Dr. Patel raised $3.5M on 2026-11-22.' | python3 bench/clean/clean.py
```

### Text grabber

`berang-grab` in `mac/` uses the macOS Accessibility API to print a window's main text as Markdown. It reads the article and skips menus, sidebars, buttons, data tables, code blocks, figures with their captions, ad slots, Wikipedia's edit links, hatnotes, taglines, and coordinates, and back matter such as References. With no arguments, it reads the focused window of the frontmost app.

```sh
cd mac && swift build -c release
.build/release/berang-grab com.apple.Safari | python3 ../bench/clean/clean.py
swift test
```

It reads other apps' text, so the app that runs it, such as your terminal, needs Accessibility access in System Settings > Privacy & Security > Accessibility.

`cargo test` in `core/` also reads the 28 saved pages in `mac/Tests/TextGrabTests/Pages` that hold a tree and the two PDFs that hold their lines, and reads an EPUB, which `core/text` opens itself: openly licensed web pages saved from WebKit and Chrome, two TextEdit documents, a VS Code editor, and five PDFs. Each page keeps its accessibility tree, compressed, and the Markdown the page reader in `core/text` read from it, so a change to the reader shows up as a diff in the `.md` files. `pages.tsv` lists each page's source and license. To record pages again, run `mac/Tests/TextGrabTests/Pages/record.sh [name ...]`. After a change to the reader, `berang-grab --replay page.json.lzma` prints what it now reads from a saved page.

### Website

`site` is berang.monosodiums.com, served by Cloudflare from `site/public`. `site/public/_redirects` sends https://berang.monosodiums.com/install to `install.sh`, so the page's install line stays short. The page's audio and word timings come from `site/tools/build-audio.sh`, which runs `berang-say site` on `site/text/hero.txt` and `hard.txt` through Berang's own cleanup and voices, writes the clips to `site/public/assets/{hero,hard}`, and rebuilds `site/public/assets/timing.js`. It needs Berang installed with the Kitten voices, and the Phonon engine for the Phonon voices; `--kitten-only` records only the Kitten voices and keeps the Phonon ones as they are. `berang-say site <text-file> <dir> <voice> ...` records one text on its own, and `site/tools/pitch.py <dir>` measures how much each voice's pitch and loudness change from sentence to sentence in its `timing.json`. Run `npx wrangler dev` in `site` to try it, and `npx wrangler deploy` to publish it.

## License

The code is GPL-3.0. Model weights are not part of this repository, and each keeps its own license. Updates use [Sparkle](https://sparkle-project.org) (MIT).
