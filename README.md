# Apprentice

A native Linux desktop app for [Muse](https://muse.ai) — Victoria, in a
window of her own.

Muse has no Linux client and no public agent API, so Apprentice takes the
same route as Meta's own Mac app: the Muse web app inside a native window,
plus the native extras a browser tab can't have.

**Stack:** Rust, GTK4, libadwaita, WebKitGTK 6.0.

## What it does

- **Persistent session.** One shared WebKit network session with its data
  under `~/.local/share/apprentice`; sign in once, stay signed in.
- **Quick Chat.** `apprentice --quick-chat` opens a compact window. The app
  is single-instance, so binding that command to a global hotkey gives you
  Mac-style quick chat. Niri example:

  ```
  Mod+Alt+A { spawn "apprentice" "--quick-chat"; }
  ```

- **Voice-ready.** Mic/camera and WebRTC are enabled for muse.ai, and media
  playback doesn't require a user gesture first.
- **Desktop notifications.** Web notifications are forwarded to the desktop.
- **Downloads** land in `~/Downloads` (never overwriting an existing file).
- **Keyboard-first chrome.** Back / forward / reload buttons, `Ctrl+R` or
  `F5` reload, `Ctrl+` `+` / `-` / `0` zoom, `Ctrl+Q` closes the window.
- **Dynamic Noctalia theming.** No baked-in colors. Noctalia renders the
  active palette into `~/.config/gtk-4.0/gtk.css`; Apprentice loads that
  file and watches it, so switching the Noctalia theme recolors the
  window live. Dark/light follows the system preference. Without
  Noctalia, it's stock Adwaita.
- **Popups stay in-window**, so sign-in flows (window.open) just work.

## Build

Needs GTK 4, libadwaita 1.5+, and WebKitGTK 6.0 development packages.

```
cargo build --release
./target/release/apprentice
```

## Install

- **Homebrew:** `brew install akinus21-forge/apprentice`
- **Niello:** ships in the image by default (systemd user service
  `apprentice.service`, desktop entry included).

For a manual install, `apprentice.desktop` and `apprentice.service` are in
this repo:

```
install -Dm755 target/release/apprentice ~/.local/bin/apprentice
install -Dm644 apprentice.desktop ~/.local/share/applications/
install -Dm644 apprentice.service ~/.config/systemd/user/
systemctl --user enable --now apprentice.service   # optional: run at login
```

## Known limits (v1)

- Chat rendering is the Muse web app — same as the official Mac app.
  There is no API for a fully native client against your personal agent.
- Voice calls ride on WebKitGTK's WebRTC support, historically its weakest
  area; chat and dictation are the reliable paths.
- No tray icon yet.
