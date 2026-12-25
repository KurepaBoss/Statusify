# Statusify on Linux

Statusify has been tested on Arch Linux with Hyprland (Wayland), the native
Spotify client and the official Discord app. Other distributions and desktops
use the same code paths described here; if something behaves differently on
yours, please open an [issue](https://github.com/KurepaBoss/Statusify/issues).

## Install

| Package | How |
| --- | --- |
| AppImage | Download `Statusify.AppImage` from the [latest release](https://github.com/KurepaBoss/Statusify/releases/latest), `chmod +x Statusify.AppImage`, run it. It can update itself (Settings → Updates). |
| `.deb` | `sudo apt install ./Statusify_<version>_amd64.deb` |
| `.rpm` | `sudo dnf install ./Statusify-<version>-1.x86_64.rpm` |
| Arch | `packaging/aur/statusify-bin` in this repository holds a PKGBUILD that repackages the `.deb`: `makepkg -si` in that folder. |
| From source | See [Build from source](#build-from-source). |

The packages install a `statusify` command and an entry in the application
launcher. They need WebKitGTK 4.1, GTK 3, the Ayatana appindicator library and
gtk-layer-shell, which the `.deb` and `.rpm` declare as dependencies and the
AppImage carries with it.

To check a download, put the release's `SHA256SUMS.txt` beside it and run
`sha256sum -c SHA256SUMS.txt --ignore-missing`.

## Spotify: with Spicetify, or without

**With Spicetify** (recommended) Statusify gets everything: Spotify's own
synced lyrics, the queue, the like button, and changes within
a millisecond. Install [Spicetify](https://spicetify.app) first, then press
**Settings → Spotify lyrics → Set up…**. A terminal opens (your `$TERMINAL`,
else the first terminal emulator found), adds Statusify's bridge to Spicetify's
extensions, keeping the ones you have, and runs `spicetify apply`, which
restarts Spotify. After a Spotify update, press it again.

**Without Spicetify** Statusify reads the player over MPRIS, the D-Bus
interface every Linux media player has: the song, the position, playing or
paused, shuffle, repeat and volume. Lyrics come from the local cache and from
[LRCLIB](https://lrclib.net). Play, pause, next, previous, seek, shuffle,
repeat, volume and *skip instrumental* work; the queue and the like button do
not. This is automatic: it starts a few seconds after Statusify finds no
bridge, and stops the moment the bridge connects. A Spotify track gets the same
id either way, so history, pinned lyrics and per-song offsets carry over.

**Settings → Spotify lyrics → Without Spicetify** chooses what may be read:

- **Spotify only** (the default): Spotify clients.
- **Any music player**: whatever player is playing (VLC, mpv, Rhythmbox, …).
  Browsers, `playerctld` and KDE Connect are never read. The song is then
  linked to Spotify only when it is a Spotify track.
- **Off**: only the Spicetify bridge.

The same setting is `mpris = spotify | any | off` under `[preferences]` in
`statusify.cfg`.

## Wayland and X11

Statusify decides at startup and writes the result to the log (`Display · …`):

- **Wayland with layer-shell** (Hyprland, Sway and other wlroots compositors,
  KDE Plasma, COSMIC): it runs as a native Wayland app. The mini player and the
  lyrics overlay are layer surfaces on the overlay layer: above every window,
  fullscreen ones included, where you put them, with no window rules. The
  locked overlay lets clicks through.
- **Wayland without layer-shell** (GNOME): it runs under XWayland, because an
  X11 window is the only kind that may place itself and stay on top there.
- **X11**: as an X11 app.

Set `GDK_BACKEND=x11` or `GDK_BACKEND=wayland` to choose yourself.

What is different about layer surfaces:

- **Dragging stays on one screen.** Drag the mini player or the unlocked
  overlay as usual; to move one to another screen, right-click the mini player
  → *Move to the next screen*, or middle-click the unlocked overlay.
- **Namespaces** for compositor rules are `statusify-mini` and
  `statusify-overlay`. For example, in Hyprland, to turn off the open/close
  animation of the overlay (it is hidden while paused and shown again on
  play): `layerrule = noanim, statusify-overlay`.
- On Hyprland the default positions keep clear of your bar (its reserved
  area); on other compositors only the screen edges are known.

The main window is an ordinary window. On Wayland it cannot place itself or
keep itself on top; *Always on top* and the remembered position are up to the
compositor there (a window rule can do both).

## Key bindings

No Wayland application can grab a key globally. The hotkeys in Settings still
work in X11 sessions, and on Wayland while an X11 window has focus. Everywhere
else, bind the matching command in your compositor or desktop settings; a
command is handed to the running Statusify and returns at once.

| Command | Does |
| --- | --- |
| `statusify --toggle-status` | Pause or resume the Discord status |
| `statusify --play-pause` | Play or pause |
| `statusify --next` / `--previous` | Skip, or go back |
| `statusify --skip-instrumental` | Jump to the next lyric line |
| `statusify --toggle-overlay` | Lyrics overlay on or off |
| `statusify --toggle-overlay-lock` | Lock or unlock the overlay |
| `statusify --toggle-mini-lock` | Lock or unlock the mini player |
| `statusify --toggle-mini` | Mini player open or closed |
| `statusify --show` | Bring the window to the front |
| `statusify --quit` | Quit |

Hyprland, for example:

```ini
bind = CTRL ALT, S, exec, statusify --toggle-status
bind = CTRL ALT, N, exec, statusify --next
bind = CTRL ALT, I, exec, statusify --skip-instrumental
bind = CTRL ALT, O, exec, statusify --toggle-overlay
```

With an AppImage, use its full path in place of `statusify`.

## Discord

Statusify talks to the Discord desktop app over its local socket
(`discord-ipc-0` … `-9`), looked for in `$XDG_RUNTIME_DIR` and the temporary
folders, and in the places the Flatpak (`app/com.discordapp.Discord`), the Snap
(`snap.discord`) and Vesktop put it. Discord in a browser has no such socket.

To start without touching Discord at all, for testing:
`statusify --disable-rpc` (or `STATUSIFY_DISABLE_RPC=1`).

## Tray, autostart, files

- **Tray.** The icon uses the StatusNotifier protocol. GNOME needs the
  *AppIndicator and KStatusNotifierItem Support* extension to show it; without
  a tray, closing the window quits instead of hiding.
- **Start at login** (Settings → Window and startup) writes
  `~/.config/autostart/StatusifyDesktop.desktop`.
- **Data and the log** are in `$XDG_DATA_HOME/statusify` (normally
  `~/.local/share/statusify`): `statusify.cfg`, `history.db`, `.env` (your
  Discord Application ID) and `statusify-rs.log`. `STATUSIFY_DATA_DIR` points
  it elsewhere.
- **Copy image** (a lyric card, the Wrapped card) stays on the clipboard while
  Statusify runs, as with any application; a clipboard manager keeps it longer.

## Build from source

Libraries and tools:

```sh
# Arch
sudo pacman -S --needed base-devel rust nodejs npm webkit2gtk-4.1 libayatana-appindicator gtk-layer-shell librsvg patchelf
# Debian, Ubuntu
sudo apt install build-essential curl libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev libgtk-layer-shell-dev librsvg2-dev libssl-dev patchelf
# Fedora
sudo dnf install @development-tools webkit2gtk4.1-devel gtk3-devel libayatana-appindicator-gtk3-devel gtk-layer-shell-devel librsvg2-devel openssl-devel patchelf
```

Node.js 24 and a stable Rust are needed (on Debian and Ubuntu, from
[nodejs.org](https://nodejs.org) and [rustup](https://rustup.rs) if the
distribution's are older).

Install for your user, with no packaging and no root:

```sh
npm ci
bash scripts/install-linux.sh
```

This puts the app in `~/.local/share/statusify-app`, links
`~/.local/bin/statusify` to it and adds the launcher entry and icon. Run it
again to update. To build the packages instead: `npx tauri build`, which
writes the `.deb`, `.rpm` and AppImage under `src-tauri/target/release/bundle/`.

Tests:

```sh
npm run build
node --test
cargo test --manifest-path src-tauri/Cargo.toml
```
