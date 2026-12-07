# Read other apps on Linux

The experimental app in `app/` reads the active Hyprland window through AT-SPI. Pick **Read** in its tray menu.
It reads the first paragraph on screen, then continues through the document. Menus, navigation, figures, and
article references follow the same rules as the Mac page reader. A text editor starts at its selection, its
visible caret, or the first paragraph on screen.

If the app has no readable accessibility tree, Berang speaks the clipboard instead. On Wayland it uses data
control to read the clipboard while the other app keeps keyboard focus. Start Berang with
`--log /tmp/berang.log` to see the fallback reason, tree-read time, starting paragraph, and time to the first
audio queued. The queue entry includes how long opening the audio device, synthesis, and enqueueing took.

## Build and run

Use Rust 1.100.0 and the native dependencies listed in [the thin app PR](https://github.com/Mona-kecil/berang/pull/115).
Run these commands in `app/`:

```sh
cargo +1.100.0 build --release --locked
target/release/berang-app --log /tmp/berang.log
```

The voice downloads on first launch. Linux warms the voice and text cleanup before the log says `voice ready`.
The player and tray stay responsive while this happens. On a CPU with simultaneous multithreading, Berang
defaults to one synthesis participant per physical core when fewer physical cores than logical CPUs are
available. Set `RAYON_NUM_THREADS` to override the pool size. Subsequent readings clean each paragraph as it is needed.

## Accessibility on Omarchy

On Read, Berang sets `org.a11y.Status.IsEnabled` on the session bus and registers a focus-event listener with the
AT-SPI registry. It also requests `ScreenReaderEnabled` when the bus provides that property. The at-spi bus launcher
on the tested Omarchy installation provides only `IsEnabled`.

Berang changes runtime bus properties. It does not write gsettings, desktop configuration, or system files.
The bus remains enabled after Berang quits so other accessibility clients can use it.

Chromium launched while the bus was disabled did not expose a tree after enabling it. Reloading the page did not
help. Restarting the test browser after enabling the bus exposed its content without `--force-renderer-accessibility`.
For Electron apps that still expose only window controls, restart with `--force-renderer-accessibility`.

An app launched with `NO_AT_BRIDGE=1` cannot expose its GTK tree. Remove that variable for the app process,
for example `env -u NO_AT_BRIDGE your-editor`. Berang cannot change another running process's environment.

The target pid and title come from `hyprctl activewindow -j` at Read, before the player opens. The worker keeps this
target even if focus changes. It matches the application by its D-Bus process id, then the exact frame title,
the sole active frame, or the sole frame. Ambiguous windows use the clipboard fallback.

The adapter reads sibling metadata concurrently in batches of at most 32. Each call times out after 150 ms.
A Read has a two-second tree budget, a 20000-node limit, and a two-million-character text limit. A cancelled or
replaced Read cannot start playback when its tree arrives. Platform code stays in `app/src/platform/linux`.

## Saved pages

`core/text/tests/pages/linux-chrome-wikipedia-otter.json` records the public
[Otter article](https://en.wikipedia.org/wiki/Otter) in Google Chrome on Omarchy. The expected reading has 79 blocks.
`linux-gtk-editor.json` records a throwaway GTK 3 text view with a menu and 60 numbered paragraphs. No standalone GTK
editor was installed. Its expected reading contains the paragraphs and omits the menu. Both use the core's neutral
saved format and run under `cargo test` on every platform. Their Markdown files keep LF line endings on Windows.

To record a test window, start a delayed capture, then focus the test window before three seconds elapse:

```sh
sleep 3
app/target/release/berang-app --save-page /tmp/page.json
```

This writes the tree and `/tmp/page.md` without opening the player or speaking. Recording has a 30-second budget.
Review the expected text and remove private content before adding a recording to the repository.

See [the L1 validation notes](linux-reading-validation.md) for the live checks and latency measurements.
