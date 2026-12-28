#!/bin/sh
# Make Ledger-x86_64.AppImage (P16-S4) from a built executable.
# Usage: scripts/appimage.sh <ledger executable> <appimagetool> <output file>
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
app="$dir/Ledger.AppDir"
mkdir -p "$app/usr/bin" "$app/usr/share/applications" "$app/usr/share/mime/packages" "$app/usr/share/icons/hicolor/scalable/apps"
cp "$1" "$app/usr/bin/ledger"
cp "$here/packaging/linux/ledger.desktop" "$app/usr/share/applications/"
cp "$here/packaging/linux/ledger-mime.xml" "$app/usr/share/mime/packages/"
cp "$here/packaging/linux/ledger.svg" "$app/usr/share/icons/hicolor/scalable/apps/"
cp "$here/packaging/linux/ledger.desktop" "$here/packaging/linux/ledger.svg" "$app/"
printf '#!/bin/sh\nexec "$(dirname "$(readlink -f "$0")")/usr/bin/ledger" "$@"\n' > "$app/AppRun"
chmod +x "$app/AppRun"
# Runs without FUSE (CI containers).
ARCH=x86_64 "$2" --appimage-extract-and-run "$app" "$3"
