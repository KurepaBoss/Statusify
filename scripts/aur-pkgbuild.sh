#!/usr/bin/env bash
# Point packaging/aur/statusify-bin/PKGBUILD at a published release:
#   bash scripts/aur-pkgbuild.sh 3.1.0
# Sets pkgver, resets pkgrel and writes the .deb's SHA-256 from the release's
# SHA256SUMS.txt (the license file's is computed from the tagged file).
# Then, in that folder: makepkg --printsrcinfo > .SRCINFO, and push it to the AUR.
set -euo pipefail
ver=${1:?usage: aur-pkgbuild.sh <version, e.g. 3.1.0>}
cd -- "$(dirname -- "$0")/../packaging/aur/statusify-bin"
base="https://github.com/KurepaBoss/Statusify/releases/download/v${ver}"
deb="Statusify_${ver}_amd64.deb"
deb_sum=$(curl -fsSL "$base/SHA256SUMS.txt" | awk -v f="$deb" '{ name = $2; sub(/^\*/, "", name) } name == f { print $1 }')
[[ ${#deb_sum} -eq 64 ]] || { echo "SHA256SUMS.txt of v${ver} has no line for $deb" >&2; exit 1; }
license_sum=$(curl -fsSL "https://raw.githubusercontent.com/KurepaBoss/Statusify/v${ver}/LICENSE" | sha256sum | cut -d' ' -f1)
sed -i -e "s/^pkgver=.*/pkgver=${ver}/" -e "s/^pkgrel=.*/pkgrel=1/" PKGBUILD
python3 - "$deb_sum" "$license_sum" <<'PY'
import pathlib, re, sys
p = pathlib.Path("PKGBUILD")
text = re.sub(r"sha256sums=\([^)]*\)", f"sha256sums=('{sys.argv[1]}'\n            '{sys.argv[2]}')", p.read_text(), count=1)
p.write_text(text)
PY
echo "PKGBUILD is at v${ver}. Next: makepkg --printsrcinfo > .SRCINFO"
