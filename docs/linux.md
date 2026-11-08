# Linux installation

This port supports the native Spotify client with Spicetify. Discord presence
uses Unix sockets on Linux. Normal launches keep Discord presence available.

On Arch Linux, install the prerequisites:

```sh
sudo pacman -S --needed base-devel rust nodejs npm webkit2gtk-4.1 libayatana-appindicator librsvg patchelf
```

From the project directory:

```sh
npm ci
cargo fetch --manifest-path src-tauri/Cargo.toml
bash scripts/install-linux.sh
bash src-tauri/resources/setup-spicetify.sh
~/.local/bin/statusify
```

The bridge setup preserves other Spicetify extensions and applies the new
configuration. Applying it can restart Spotify. The app installs for the current
user, with a Statusify entry in the application launcher. Updates use the same
install script. No system service or autostart entry is enabled by installation.

For verification without publishing any Discord presence, launch:

```sh
~/.local/bin/statusify --disable-rpc
```

This blocks Discord connections, reconnects, and test-presence actions, including
when an Application ID is saved. Lyrics, playback controls, history, and settings
remain available. `STATUSIFY_DISABLE_RPC=1` is an equivalent environment switch.

Normal app-menu launches and `~/.local/bin/statusify` use the saved Discord
Application ID and allow presence. Quit a verification instance before launching
normally; a second launch otherwise focuses the existing instance. The Discord
IPC transport has not been tested against the user's Discord client, and no live
presence test was performed during porting.

Data and logs live in `$XDG_DATA_HOME/statusify` (normally
`~/.local/share/statusify`). `STATUSIFY_DATA_DIR` and existing portable data beside
the executable still take precedence. The application files are separate, in
`~/.local/share/statusify-app`.

On Hyprland, the launcher defaults to XWayland (`GDK_BACKEND=x11`) for the app's
window-positioning and shortcut APIs. Compositor rules may override floating,
positioning, and always-on-top behavior; shortcut capture outside XWayland apps
depends on the compositor. Set `GDK_BACKEND=wayland` explicitly to use native
Wayland, with those limitations. Windows-only registry migration, NSIS updating,
and Win32 overlay clipping are not used on Linux.

Frontend checks (no Discord connection):

```sh
npm run build
node --test --test-isolation=none tests-ts/*.test.mjs tests/bridge_js.test.mjs tests/win_common.test.mjs tests/version_sync.test.mjs
rustc --edition=2021 --test tests/linux_paths.rs -o /tmp/statusify-path-tests
/tmp/statusify-path-tests --test-threads=1
```
