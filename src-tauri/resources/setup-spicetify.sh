#!/usr/bin/env bash
set -euo pipefail
bridge=${1:-"$(dirname -- "$0")/lyrics-bridge.js"}
if command -v spicetify >/dev/null 2>&1; then
    spicetify_bin=$(command -v spicetify)
elif [[ -x "$HOME/.spicetify/spicetify" ]]; then
    spicetify_bin="$HOME/.spicetify/spicetify"
else
    echo 'Install Spicetify before setting up the Spotify bridge.' >&2
    exit 1
fi
config_file=$("$spicetify_bin" -c)
extension_dir="$(dirname -- "$config_file")/Extensions"
mkdir -p -- "$extension_dir"
install -m644 -- "$bridge" "$extension_dir/lyrics-bridge.js"
# Spicetify adds this extension while preserving existing extensions.
"$spicetify_bin" config extensions lyrics-bridge.js
"$spicetify_bin" apply
echo 'Statusify bridge installed. Discord RPC is controlled separately by Statusify.'
