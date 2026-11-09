#!/usr/bin/env bash
# Build Statusify and install it for the current user (no root):
#   ~/.local/share/statusify-app/statusify   the app
#   ~/.local/bin/statusify                   a link to it, for the command line
#   an entry in the application launcher, and the icon
# Running it again updates the install. Pass --skip-build to install what is
# already built. Data lives elsewhere (~/.local/share/statusify) and is not touched.
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
if [[ "${1:-}" != --skip-build ]]; then
    npm run build
    cargo build --release --features tauri/custom-protocol --manifest-path src-tauri/Cargo.toml --jobs "${CARGO_BUILD_JOBS:-2}"
fi
data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
app_dir="$data_home/statusify-app"
bin_dir="$HOME/.local/bin"
desktop_dir="$data_home/applications"
mkdir -p -- "$app_dir" "$bin_dir" "$desktop_dir"

# The new binary is moved into place in one step, so a running Statusify
# keeps its old file until it is restarted.
install -m755 src-tauri/target/release/statusify-rs "$app_dir/statusify.new"
mv -f -- "$app_dir/statusify.new" "$app_dir/statusify"
ln -sfn -- "$app_dir/statusify" "$bin_dir/statusify.new"
mv -fT -- "$bin_dir/statusify.new" "$bin_dir/statusify"

for size in 32 128; do
    icon_dir="$data_home/icons/hicolor/${size}x${size}/apps"
    mkdir -p -- "$icon_dir"
    install -m644 "src-tauri/icons/${size}x${size}.png" "$icon_dir/statusify.png"
done
icon_dir="$data_home/icons/hicolor/256x256/apps"
mkdir -p -- "$icon_dir"
install -m644 "src-tauri/icons/128x128@2x.png" "$icon_dir/statusify.png"

# Desktop Exec uses desktop-entry quoting, not shell escaping.
python3 - "$app_dir/statusify" "$desktop_dir/statusify.desktop" <<'PY'
import pathlib, sys
exe = sys.argv[1].replace('\\', '\\\\').replace('"', '\\"').replace('`', '\\`').replace('$', '\\$').replace('%', '%%')
pathlib.Path(sys.argv[2]).write_text(
    '[Desktop Entry]\nType=Application\nName=Statusify\n'
    'Comment=Synced Spotify lyrics on your Discord status\n'
    f'Exec="{exe}"\nIcon=statusify\nTerminal=false\n'
    'Categories=AudioVideo;Audio;\nStartupWMClass=statusify\n')
PY

# What the first beta installed under other names.
rm -f -- "$desktop_dir/com.statusify.app.desktop" "$app_dir/statusify-rs" "$data_home/icons/hicolor/256x256/apps/com.statusify.app.png"
# An autostart entry written by the beta starts the binary that was just removed.
autostart="${XDG_CONFIG_HOME:-$HOME/.config}/autostart/StatusifyDesktop.desktop"
if [[ -f "$autostart" ]] && grep -q 'statusify-app/statusify-rs' "$autostart"; then
    sed -i "s|statusify-app/statusify-rs|statusify-app/statusify|" "$autostart"
fi

if command -v update-desktop-database >/dev/null; then update-desktop-database "$desktop_dir" || true; fi
if command -v gtk-update-icon-cache >/dev/null; then gtk-update-icon-cache -qtf "$data_home/icons/hicolor" 2>/dev/null || true; fi
echo "Installed. Start it from the application launcher, or run: $bin_dir/statusify"
echo "Command-line actions for key bindings: statusify --help"
