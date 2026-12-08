# Read other apps on Linux

The experimental app in `app/` reads the active Hyprland window through AT-SPI. Pick **Read** in its tray menu.
Reading starts at the text you selected, at the paragraph you clicked if it is still on screen, or at the first
paragraph on screen, then continues through the document. Menus, navigation, figures, and
article references follow the same rules as the Mac page reader. A text editor starts at its selection, its
visible caret, or the first paragraph on screen.

If the app has no readable accessibility tree, Berang reads nothing and shows a notice that names the app and asks
you to restart it. For Chrome-based apps it also says to turn on a setting first. It never reads the clipboard or the highlighted text, because both can be older than
what you are looking at. Start Berang with `--log /tmp/berang.log` to see the fallback reason, tree-read time,
starting paragraph, and the time until the page was captured.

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

When it starts, Berang sets `org.a11y.Status.IsEnabled` on the session bus and registers a focus-event listener
with the AT-SPI registry. It keeps that connection for as long as it runs, including after a failed Read, and
reconnects only when the connection is gone. It also requests `ScreenReaderEnabled` when the bus provides that property. The at-spi bus launcher
on the tested Omarchy installation provides only `IsEnabled`.

Berang changes runtime bus properties. It does not write gsettings, desktop configuration, or system files.
When the last listener disconnects, including Berang on quit, the at-spi bus launcher sets `IsEnabled` back to
false. An app started while it was false needs a restart after Berang is running.

Chromium launched while the bus was disabled did not expose a tree after enabling it. Google Chrome started
after enabling the bus on the tested Omarchy installation still exposed only an empty window frame. Starting it with
`--force-renderer-accessibility` exposed the whole page, and `ACCESSIBILITY_ENABLED=1` did not. Electron apps such as
T3 Code behave the same way. The notice for an app without a tree points to
[the steps for adding the flag](../README.md#chrome-and-electron-apps-on-linux).

An app launched with `NO_AT_BRIDGE=1` cannot expose its GTK tree. Remove that variable for the app process,
for example `env -u NO_AT_BRIDGE your-editor`. Berang cannot change another running process's environment.

The target pid and title come from `hyprctl activewindow -j` at Read, before the player opens. The worker keeps this
target even if focus changes. It matches the application by its D-Bus process id, then the exact frame title,
the sole active frame, or the sole frame. Ambiguous windows get the same notice.

The adapter reads sibling metadata concurrently in batches of at most 32. Each call times out after 150 ms.
A Read has a two-second tree budget, a 20000-node limit, and a two-million-character text limit. A cancelled or
replaced Read cannot start playback when its tree arrives. Platform code stays in `app/src/platform/linux`.

## Player and word highlight

On Hyprland the player sits at the right edge of the active monitor across workspaces. The highlight uses a
transparent overlay with an empty input region. It repaints from the word the session reports from the sample the
audio device is playing, with word starts estimated from the synthesized audio. Pausing holds the word while Berang continues to check its position.

Chromium on Wayland reports a zero-origin frame in AT-SPI Screen coordinates. Its Window text extents start at the
web viewport, 56 logical pixels below the frame origin in the test window. At 150% scaling, Chromium reports
the frame in logical pixels and the viewport and text in device pixels. Berang checks the viewport against
Hyprland's output scale before converting it. During a resize, Chromium can report a new frame before updating
the viewport. Berang waits for those bounds to agree before drawing. It checks the word's original text and
fresh bounds against the viewport, window, and output. If the source loses focus, the word scrolls offscreen,
or the coordinates cannot be reconciled, the mark disappears. Reading continues.

Desktops without layer-shell, such as GNOME, place the player as a normal window. Highlight geometry currently
requires a native Wayland source on Hyprland.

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

## Read shortcut on Omarchy

The portal needs Berang's desktop entry. The package installs it. When building from source, put
`berang-app` on your session's `PATH`, then run this command from the repository root:

```sh
install -Dm644 packaging/aur/org.berang.Berang.desktop "${XDG_DATA_HOME:-$HOME/.local/share}/applications/org.berang.Berang.desktop"
```

Start Berang before using the shortcut. Press Super+R to read, and press it again to stop. The GlobalShortcuts
portal receives `LOGO+r` as the suggested key. Use `berang-app --read-shortcut 'LOGO+F8'` to suggest a
different key on desktops that let the portal choose the binding.

Hyprland assigns the keys. Add this line to `~/.config/hypr/bindings.lua` on Omarchy:

```lua
hl.bind("SUPER + R", hl.dsp.global("org.berang.Berang:read"))
```

If the portal is unavailable, use this line instead:

```lua
o.bind("SUPER + R", "Read or stop reading", "berang-app --read")
```

For a Hyprland installation that uses `hyprland.conf`, the portal binding is
`bind = SUPER, R, global, org.berang.Berang:read`. The fallback is
`bind = SUPER, R, exec, berang-app --read`. Change the keys in either binding to suit your keyboard.

`berang-app --read` sends the same request to the running app. If Berang is closed, it prints an error and exits.

Starting `berang-app` again while Berang runs opens its window.

## Read a screen area or image

Choose **Read Screen Area** in the tray, then drag over the text. Press Escape to cancel the pick. On
Hyprland, the Screenshot portal needs `xdg-desktop-portal-hyprland`, `slurp`, and `grim`.

To hear text in an image, choose or drop a PNG, JPEG, WebP, GIF, TIFF, or BMP file in Berang. Then press
**Read File**. Berang downloads about 12 MB of text recognition models with the first voice. Recognition
runs on your device and supports the Latin alphabet.

The screen area shortcut starts unbound. To use Super+Alt+A on Omarchy, add this line to
`~/.config/hypr/bindings.lua`:

```lua
hl.bind("SUPER + ALT + A", hl.dsp.global("org.berang.Berang:read-screen-area"))
```

For Hyprland installations that use `hyprland.conf`, use
`bind = SUPER ALT, A, global, org.berang.Berang:read-screen-area`.
