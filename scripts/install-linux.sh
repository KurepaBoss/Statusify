#!/usr/bin/env bash
# Install the native binary and desktop entry for the current user.
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
if [[ "${1:-}" != --skip-build ]]; then
    npm run build
    cargo build --offline --release --features tauri/custom-protocol --manifest-path src-tauri/Cargo.toml --jobs "${CARGO_BUILD_JOBS:-2}"
fi
app_dir="${XDG_DATA_HOME:-$HOME/.local/share}/statusify-app"
bin_dir="$HOME/.local/bin"
desktop_dir="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
icon_dir="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/256x256/apps"
mkdir -p -- "$app_dir" "$bin_dir" "$desktop_dir" "$icon_dir"
install -m755 src-tauri/target/release/statusify-rs "$app_dir/statusify-rs.new"
mv -f -- "$app_dir/statusify-rs.new" "$app_dir/statusify-rs"
install -m644 src-tauri/icons/128x128@2x.png "$icon_dir/com.statusify.app.png"
# Normal launches retain Discord presence. Verification uses --disable-rpc.
cat > "$bin_dir/statusify" <<'LAUNCHER'
#!/usr/bin/env bash
set -euo pipefail
# XWayland supports the positioning and global shortcuts used by this app.
export GDK_BACKEND="${GDK_BACKEND:-x11}"
exec "${XDG_DATA_HOME:-$HOME/.local/share}/statusify-app/statusify-rs" "$@"
LAUNCHER
chmod 755 "$bin_dir/statusify"
# Desktop Exec uses desktop-entry quoting, not shell escaping.
python3 - "$bin_dir/statusify" "$desktop_dir/com.statusify.app.desktop" <<'PY'
import pathlib, sys
exe = sys.argv[1].replace('\\', '\\\\').replace('"', '\\"').replace('`', '\\`').replace('$', '\\$').replace('%', '%%')
pathlib.Path(sys.argv[2]).write_text(
    '[Desktop Entry]\nType=Application\nName=Statusify\n'
    'Comment=Synced Spotify lyrics\n'
    f'Exec="{exe}"\nIcon=com.statusify.app\nTerminal=false\n'
    'Categories=AudioVideo;Audio;\nStartupWMClass=statusify-rs\n')
PY
if command -v update-desktop-database >/dev/null; then update-desktop-database "$desktop_dir"; fi
echo "Installed $bin_dir/statusify. Use --disable-rpc for verification without Discord presence."
