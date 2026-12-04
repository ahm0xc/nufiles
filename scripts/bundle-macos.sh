#!/usr/bin/env bash
# Builds NuFiles in release mode and wraps it in a signed (ad hoc) .app bundle.
# Output: target/release/bundle/NuFiles.app
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

cargo build --release -p nufiles

version="$(cargo metadata --no-deps --format-version 1 \
  | python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="nufiles"))')"
app="target/release/bundle/NuFiles.app"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/nufiles "$app/Contents/MacOS/nufiles"
cp crates/app/assets/icon.icns "$app/Contents/Resources/NuFiles.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>NuFiles</string>
  <key>CFBundleDisplayName</key><string>NuFiles</string>
  <key>CFBundleIdentifier</key><string>me.ahm0xc.nufiles</string>
  <key>CFBundleExecutable</key><string>nufiles</string>
  <key>CFBundleIconFile</key><string>NuFiles</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  <key>NSDesktopFolderUsageDescription</key><string>NuFiles needs access to your Desktop folder to browse it.</string>
  <key>NSDocumentsFolderUsageDescription</key><string>NuFiles needs access to your Documents folder to browse it.</string>
  <key>NSDownloadsFolderUsageDescription</key><string>NuFiles needs access to your Downloads folder to browse it.</string>
  <key>NSRemovableVolumesUsageDescription</key><string>NuFiles needs access to removable volumes to browse them.</string>
</dict>
</plist>
PLIST

codesign --force --sign - "$app" >/dev/null
echo "$app"
