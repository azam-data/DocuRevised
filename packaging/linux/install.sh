#!/bin/sh
# Add Ledger to the desktop's menu and open .ldg files with it, for this user
# only (no root). Usage: ./install.sh <path to the ledger program or AppImage>
set -eu
here=$(cd "$(dirname "$0")" && pwd)
program=$(readlink -f "$1")
data="${XDG_DATA_HOME:-$HOME/.local/share}"
mkdir -p "$data/applications" "$data/mime/packages" "$data/icons/hicolor/scalable/apps"
sed "s|^Exec=.*|Exec=\"$program\" %f|" "$here/ledger.desktop" > "$data/applications/ledger.desktop"
cp "$here/ledger-mime.xml" "$data/mime/packages/"
cp "$here/ledger.svg" "$data/icons/hicolor/scalable/apps/"
update-mime-database "$data/mime" 2>/dev/null || true
update-desktop-database "$data/applications" 2>/dev/null || true
echo "Ledger added to the menu."
