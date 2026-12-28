#!/bin/sh
# Make Ledger.app (P16-S3) from a built executable, with the .ldg file type.
# Usage: scripts/macos_bundle.sh <ledger executable> <output folder>
set -eu
app="$2/Ledger.app"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$(dirname "$0")/../crates/ledger-app/Cargo.toml" | head -1)
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$1" "$app/Contents/MacOS/ledger"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Ledger</string>
  <key>CFBundleIdentifier</key><string>io.github.azam-data.ledger</string>
  <key>CFBundleExecutable</key><string>ledger</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleDocumentTypes</key><array><dict>
    <key>CFBundleTypeName</key><string>Ledger document</string>
    <key>CFBundleTypeRole</key><string>Editor</string>
    <key>LSHandlerRank</key><string>Owner</string>
    <key>LSItemContentTypes</key><array><string>io.github.azam-data.ledger.document</string></array>
  </dict></array>
  <key>UTExportedTypeDeclarations</key><array><dict>
    <key>UTTypeIdentifier</key><string>io.github.azam-data.ledger.document</string>
    <key>UTTypeDescription</key><string>Ledger document</string>
    <key>UTTypeConformsTo</key><array><string>public.data</string></array>
    <key>UTTypeTagSpecification</key><dict>
      <key>public.filename-extension</key><array><string>ldg</string></array>
    </dict>
  </dict></array>
</dict></plist>
PLIST
# Ad-hoc signature: Apple silicon refuses to run completely unsigned programs.
codesign --force --sign - "$app"
