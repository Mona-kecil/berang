# GPUI windows spike (P2)

A throwaway app that answers one question from [the cross-platform plan](../../docs/cross-platform-plan.md):
can GPUI make Berang's two windows on macOS, Windows 11, and Hyprland? Nothing here ships.

- **Player**: a 64 x 200 pt window at the right edge with Play and Close. Showing it and clicking it must never take
  the keyboard from the app in front. Mac and Windows use `WindowKind::PopUp`. Hyprland uses a layer-shell surface on
  the overlay layer, anchored right, with no keyboard interactivity.
- **Highlight**: a borderless transparent window drawing a translucent rectangle at `--highlight x,y,w,h` (screen
  points, top left origin). Clicks pass through. Mac sets `ignoresMouseEvents` on the NSWindow through the raw handle.
  Windows adds `WS_EX_LAYERED | WS_EX_TRANSPARENT`. Wayland uses layer-shell with an empty input region.
- **Tray** (`tray-icon` 0.28): Show player, Hide player, Show highlight, Hide highlight, Quit. Linux uses the crate's
  `ksni` backend, which is StatusNotifierItem over D-Bus on its own thread and needs no GTK loop. The extra Hide
  highlight item is there because a click-through window can't be closed any other way.
- **Accessibility**: both buttons set `role(Role::Button)` and `aria_label` ("Play", later "Pause", and "Close"),
  which GPUI hands to AccessKit.
- **No global shortcut** (the owner deferred them). `--show-after <seconds>` opens the player late, so another app can
  be in front first. `--log <file>` appends what the spike does, for runs started with `open`.

Pinned Zed commit: `344bcda06a42124147911e689684d48a8853ef6b` (2026-12-06, "context_server: Send
notifications/cancelled when request times out"). The crates.io `gpui` (0.2.2) is stale. `Cargo.lock` was seeded from
Zed's own lockfile so every dependency matches what Zed builds. Zed's `[patch.crates-io]` entries that gpui needs
(`async-task`, `calloop`, `khronos-egl`) are copied into `Cargo.toml`, because a git dependency's workspace patches
are ignored. `rust-toolchain.toml` pins Rust 1.100.0, Zed's version.

## Results

| Feature | Mac | Windows 11 | Hyprland (Omarchy) |
|---|---|---|---|
| Player appears via `--show-after`, frontmost app unchanged | pass | not run yet | pass: overlay layer surface, focus unchanged |
| Player is 64 x 200 at the right edge | pass | not run yet | pass: x=2496 on a 2560 wide output, centered below the bar |
| Click Play: frontmost app unchanged | pass | not run yet | pass (owner) |
| Click Play: keys still reach the app in front | pass, after a fix (below) | not run yet | pass (owner): typing stayed in the terminal |
| Highlight drawn at the given rect | pass | not run yet | pass (owner saw it) |
| Click inside the highlight lands in the app below | pass | not run yet | pass (owner): the window under it took the click |
| Tray icon, five menu items work | pass | not run yet | pass (owner used all five from the bar) |
| Tray is StatusNotifierItem | n/a | n/a | pass |
| Screen reader or tree shows Play and Close | pass (AX tree) | not run yet | pass: AT-SPI shows two push buttons, Play and Close |
| Idle CPU under 1% | pass | not run yet | pass: 0.00% |
| Memory under 80 MB | pass | not run yet | fail as RSS: 148 MB release, 181 MB debug; 38 MB is its own, the rest is GPU driver libraries |
| Builds for the target | pass (build and run) | pass, with a stubbed resource compiler | pass, with no code changes |

VoiceOver itself was not run on the Mac. The Accessibility tree is what VoiceOver reads, and it carries both labels.

### Mac evidence (this Mac, debug build, 2026-12-06)

`tools/mac-test.sh` makes a throwaway TextEdit document, starts the spike behind it with
`--show-after 5 --highlight <rect over the text>`, and prints one line per check. All 22 pass:

- Frontmost app is TextEdit before the player appears, after it appears, after clicking Play, and after every tray
  action. The highlight and the player are `layer=101` windows of the spike, 64 x 200 at x=1616 on a 1680 pt wide
  screen.
- A key pressed after clicking Play inserts into the TextEdit document. The spike has no key or main window.
- A click at the center of the highlight puts the insertion point on the line under it (line 8 in the run above), and a
  key press then lands there.
- The AX tree of the spike shows `AXButton title="Play"` and `AXButton title="Close"`. It is built on the first
  Accessibility query, so the first read comes back empty and the second one has the buttons. That is AccessKit's lazy
  tree, not a bug in the spike.
- The tray item exists in the menu bar, and Show player, Hide player, Hide highlight, Show highlight, and Quit each do
  what they say without activating the app. Close in the player closes it.
- Idle for 30 s with the player and highlight shown: 0.00 to 0.02% CPU. Memory: 19 MB footprint (`footprint`,
  `top`), and 12 to 68 MB resident depending on when it is read (it is 64 MB just after launch and pages out to 12 MB).
  A debug build; release will be smaller.

### What the spike had to add (the Go caveats)

1. **Mac: a click on the PopUp panel takes the keyboard.** GPUI makes every window answer `canBecomeKeyWindow` with
   YES. Measured before the fix: TextEdit stayed the frontmost app, but after clicking Play two key presses went
   nowhere in TextEdit, and a control press after clicking TextEdit worked. Calling `setBecomesKeyOnlyIfNeeded:YES` on
   the panel through the raw handle (`native::no_activate`) fixes it. With that, the keys land in TextEdit. G2 needs
   this line, and a hover or drag in the real player needs a recheck, since the real player has no text input.
2. **Mac: no text without a feature flag.** `gpui_platform` needs `features = ["font-kit"]`. Without it `gpui_macos`
   draws no text at all, and the buttons came out blank.
3. **Windows: PopUp does not stop activation.** GPUI's style is `WS_EX_TOOLWINDOW | WS_EX_TOPMOST` with no
   `WS_EX_NOACTIVATE`, so a click will activate the player. The spike adds `WS_EX_NOACTIVATE` through the HWND
   (`native::no_activate`). This is the first thing to check on Windows.
4. **Windows: layered and DirectComposition.** GPUI creates windows with `WS_EX_NOREDIRECTIONBITMAP` when it uses
   DirectComposition. Adding `WS_EX_LAYERED` to that window may draw nothing or may fail. The highlight calls
   `SetLayeredWindowAttributes` so a layered window shows. If the highlight is invisible on Windows, this is the
   suspect, and a fallback is a region with `SetWindowRgn`, or hit-testing with `WM_NCHITTEST` returning `HTTRANSPARENT`.
5. **Accessory app.** `cx.set_activation_policy(Accessory)` keeps it out of the Dock. The `.app` made by
   `mac-app.sh` also sets `LSUIElement`. Berang's real app is already an accessory app.

### Cross builds from the Mac

- **Windows** (`cargo check --target x86_64-pc-windows-msvc`): passes, including `native.rs`'s Win32 code and the
  tray. It needs a resource compiler for gpui's manifest (`llvm-rc`), which the Mac doesn't have. A shell script that
  creates an empty output file in its place got past that. Only `check` works this way; a real build on Windows uses the
  SDK's `rc.exe`.
- **Linux** (`cargo check --target x86_64-unknown-linux-gnu`): blocked on the Mac. `wayland-backend`'s build script
  compiles C and needs a Linux compiler and libc headers, and more crates after it need `pkg-config` and the Wayland and
  xkbcommon libraries. The Mac had 1.6 GB free disk, too little for a Linux container. The Omarchy laptop built the
  Linux-only code (`main.rs` layer-shell options, `native.rs` `set_input_region`, the `ksni` tray) first try, with no
  changes: 4 min 6 s for a debug build, 2 min 46 s more for release, about 3.5 GB of `target/` for the debug build.

## Build and test on the Mac

```
cd spikes/gpui-windows
cargo build
./mac-app.sh                 # target/BerangSpike.app, bundle ID dev.berang.gpui-spike, LSUIElement
tools/mac-test.sh            # needs Accessibility access for the terminal; SKIP_PERF=1 skips the 30 s sample
```

The bundle ID differs from Berang's, so the spike never touches the installed app's settings.

## Build and test on Windows 11 (not run yet)

Prerequisites: Git, [rustup](https://rustup.rs) (the repo's `rust-toolchain.toml` installs Rust 1.100.0 on first use),
and Visual Studio 2022 Build Tools with "Desktop development with C++" and the Windows 11 SDK. On the Arm VM, use the
default host target (`aarch64-pc-windows-msvc`).

```
git clone <the Berang repo> ; cd berang
git checkout spike/gpui-windows
cd spikes\gpui-windows
cargo build
```

The first build fetches Zed's repository and takes a while. Then:

1. Open Notepad, type a few words, and leave it in front.
2. In a second terminal, start `target\debug\gpui-windows.exe --show-after 8 --highlight 300,300,400,80 --log %TEMP%\spike.log`
   and click back into Notepad within 8 s. The rect is in logical pixels (physical pixels divided by the display scale);
   move it over some Notepad text.
3. Run `powershell -File tools\win-watch.ps1 -Seconds 45` during steps 2 and 4 to 7. It prints the foreground window
   each second and ends with CPU and memory.
4. **Appears without focus.** At 8 s the player shows at the right edge. Pass: the foreground window stays Notepad and the
   caret keeps blinking.
5. **Click Play.** Pass: the foreground window stays Notepad, and a key you type goes into Notepad. The log shows
   `play clicked`. If focus moves, caveat 3 above failed.
6. **Highlight click-through.** Click inside the highlight on Notepad text. Pass: the caret moves there.
   If the highlight isn't drawn, see caveat 4.
7. **Tray.** The icon is in the notification area (it may be under the `^`). Pass: Show player, Hide player, Show
   highlight, Hide highlight, and Quit all work.
8. **Accessibility.** Run Narrator (Win+Ctrl+Enter) and move the mouse over each button, or use Accessibility
   Insights for Windows or `inspect.exe` from the SDK. Pass: two Button elements named "Play" and "Close".
9. **Perf.** Leave the player shown and idle during the `win-watch.ps1` run. Pass: under 1% CPU and under 80 MB.

Fill the Windows column of the table, and note any step that failed with what Notepad did.

## Build and test on Omarchy (Hyprland, run once)

Packages (from Zed's Arch instructions). The run below built with these already installed and without `cmake`, so
`cmake` is left out. `vulkan-tools` (for `vulkaninfo`) and `accerciser` were not installed:

```
sudo pacman -S --needed base-devel git rustup pkgconf alsa-lib fontconfig freetype2 openssl zstd \
  wayland libxkbcommon vulkan-icd-loader mesa jq
git clone <the Berang repo> && cd berang && git checkout spike/gpui-windows && cd spikes/gpui-windows
cargo build
```

GPUI draws with Vulkan, so `vulkaninfo --summary` should list a GPU first. Then:

1. Open two windows side by side, A (a text editor such as `gnome-text-editor`, or a terminal with `nvim`) and B (another
   editor or terminal), and focus A.
2. In a third window, run `target/debug/gpui-windows --show-after 8 --highlight X,Y,W,H --log /tmp/spike.log`, with the
   rect over window B in output coordinates (`hyprctl monitors` and `hyprctl clients` give the numbers), then click into A.
   Start `tools/hypr-watch.sh 45` in a fourth window. Layer margins are relative to the output's usable area, below the
   bar, not the whole layout: `--highlight 300,300,...` on a 26 px bar landed at y=326 in `hyprctl layers`.
3. **Appears without focus.** At 8 s the player shows at the right edge, centered vertically. Pass: `hypr-watch.sh`
   still prints A as focused, and lists `berang-player@level3` (overlay) and `berang-highlight@level3` under layers.
4. **Click Play.** Pass: focus is still A, and typed keys go into A. The log shows `play clicked`.
5. **Highlight click-through.** Click inside the highlight over B. Pass: B becomes the focused window and gets the
   click. This works because the input region is empty.
6. **Tray.** The icon shows in Omarchy's bar (waybar tray). `busctl --user introspect org.kde.StatusNotifierWatcher
   /StatusNotifierWatcher` lists it under `RegisteredStatusNotifierItems`. Pass: the five menu items work.
7. **Accessibility.** Install `accerciser` and find the `gpui-windows` application, or run Orca. Pass: two buttons named
   "Play" and "Close". A layer-shell surface with no keyboard interactivity can't take focus, so Orca may not reach it by
   tabbing. The tree is the thing to check.
8. **Perf.** The `hypr-watch.sh` summary line. Pass: under 1% of a core and under 80 MB.

If layer-shell creation fails, the log shows `player failed: ...` with the compositor's error.

### Omarchy evidence (2026-12-06, Hyprland 0.56.2, Omarchy, Linux 7.2.15, Rust 1.100.0)

Run on the owner's laptop while it was in use, with no synthetic key presses or clicks. Two outputs: HDMI-A-1
(2560 x 1440, scale 1) and eDP-1 (1920 x 1080, scale 1.5), each with a 26 px bar. Chrome was the focused window, not a
terminal or editor, and the spike chose HDMI-A-1.

- **Build:** passed, no compile errors in the layer-shell, input-region, or `ksni` tray code. `rustup` was installed
  into the home folder (`sudo -n` needs a password); every system package was already there. Disk went from 18 GB free
  to 16 GB after both builds.
- **Layers:** `hyprctl layers -j` lists `berang-highlight` (300, 326, 400 x 80) and `berang-player` (2496, 633, 64 x 200)
  under level `3`, the overlay layer, on HDMI-A-1. The player is at the right edge (2496 + 64 = 2560) and centered in the
  area under the bar.
- **Focus:** `hyprctl activewindow` showed the same Chrome window (`0x56501af1b470`) before the spike started and 8 s
  later, after the player had appeared. The wire trace has `set_keyboard_interactivity(0)` on both surfaces.
- **Empty input region:** `WAYLAND_DEBUG=1` shows `wl_compositor.create_region(wl_region#114)`, then
  `wl_surface#31.set_input_region(wl_region#114)` on the highlight surface, and no `wl_region.add` anywhere in the
  run. The compositor does not report input regions, so this is the closest proof short of a click.
- **Tray:** `RegisteredStatusNotifierItems` on `org.kde.StatusNotifierWatcher` (owned by quickshell, Omarchy's bar)
  lists `org.kde.StatusNotifierItem-<pid>-1/StatusNotifierItem`. Its `com.canonical.dbusmenu` layout has Show player,
  Hide player, Show highlight, Hide highlight, and Quit, in that order, with separators. Sending each item a `clicked`
  event over D-Bus (`busctl --user call -- <name> /MenuBar com.canonical.dbusmenu Event isvu <id> clicked s "" 0`)
  removed and restored the matching layer in `hyprctl layers`, and Quit ended the process.
- **Accessibility:** `org.a11y.Status IsEnabled` was `false`, so AccessKit had not published a tree and the spike was
  not among the AT-SPI applications. Turning it on is session-wide (it makes other apps build trees), so it was left
  for the owner's Orca run.
- **Perf (30 s, player and highlight shown):** CPU 0.00% of one core. RSS was 181 MB debug and 148 MB release, over the
  80 MB target. Of the release figure, 38 MB is anonymous memory. Most of the rest is file-backed GPU driver code that
  Vulkan loads into the process: `libnvidia-gpucomp` 27 MB, `libLLVM` 16 MB, `libnvidia-rtcore` 11 MB,
  `libnvidia-glcore` 9 MB, `libgallium` 8 MB. The release binary itself accounts for 19 MB. The laptop has an Intel
  UHD and an NVIDIA RTX 3050 Mobile, so this figure depends on which driver Vulkan picks.
- **`tools/hypr-watch.sh` fix:** it printed `@levelnull` because `hyprctl layers -j` keys layers by level instead of
  giving each one a `level` field. It now reads the key.

### Owner's run on Omarchy (2026-12-06)

- The owner showed the player and highlight, clicked Play eight times (`play clicked` in the log), and kept typing in a
  terminal: keys stayed there. A click inside the highlight reached the window under it. All five tray items worked
  from the bar.
- Accessibility, read by an agent with the owner's approval: with `org.a11y.Status IsEnabled` set to true and the spike
  restarted, AT-SPI (Python `gi`, Atspi 2.0) lists `[application] 'gpui-windows'` > `[frame]` > `[button] 'Play'`,
  `[button] 'Close'`, on the first read. IsEnabled was set back to false afterwards. Berang on Linux will have to turn
  it on itself, as Orca does, because it is off by default on Omarchy.

### For the owner on Omarchy

Start the spike with `target/release/gpui-windows --show-after 8 --highlight 300,300,400,80 --log /tmp/spike.log`
(or the debug binary), put a terminal or editor in front, and run `tools/hypr-watch.sh 45` from another terminal.

1. After 8 s, the player is a narrow pill at the right edge and the highlight is a translucent box. Confirm both are
   visible and that the window you were typing in still takes keys.
2. Click Play in the player. The log shows `play clicked`, the focused window in `hypr-watch.sh` does not change, and
   the next key you type lands in your window.
3. Click inside the highlight over another window. That window takes the click and becomes focused.
4. Find the tray icon in the bar and click each of the five menu items. Close in the player closes it.
5. Install `accerciser` (`sudo pacman -S accerciser`), start it, and open the `gpui-windows` application. It lists two
   buttons named Play and Close. If the application is missing, AT-SPI is off: turn on screen reader support in the
   session first. A layer surface with no keyboard interactivity can't be tabbed to, so the tree is the check, and Orca
   may not reach it.
6. Decide whether the memory figure matters. The 148 MB RSS is mostly GPU driver libraries, and the figure was
   measured only with the driver Vulkan picked by default on this hybrid Intel and NVIDIA laptop.

## Files

- `src/main.rs`: arguments, the window options for each system, opening and closing windows.
- `src/views.rs`: the player and highlight views.
- `src/native.rs`: click-through and no-activation on the raw handle, one block per system.
- `src/tray.rs`: the tray icon and menu.
- `mac-app.sh`, `tools/`: the Mac wrapper and checks, and the Windows and Hyprland watchers.
