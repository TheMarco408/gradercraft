#!/bin/sh
# Build GraderCraft.app (macOS) from this folder: a release build, so the web
# app is embedded in the executable. The app lands in target/release/.
# Usage: sh apps/desktop/make-app.sh [--install]
#   --install  also replace the copy in /Applications, which is what an icon in
#              the Dock or Launchpad opens. Quit GraderCraft first. Courses and
#              grades are kept elsewhere and are not touched.
set -eu
INSTALL=
case "${1:-}" in
  "") ;;
  --install) INSTALL=yes ;;
  *) echo "Usage: sh apps/desktop/make-app.sh [--install]" >&2; exit 2 ;;
esac
# Another folder can be given, to try the script without touching the real app.
INSTALLED="${GRADERCRAFT_INSTALL_DIR:-/Applications}/GraderCraft.app"

# Stop when the installed app is open: replacing it could interrupt a save.
refuse_if_open() {
  if pgrep -f "$INSTALLED/Contents/MacOS/" >/dev/null; then
    echo "GraderCraft is open. Quit it, then run this again." >&2
    exit 1
  fi
}
# Checked before the build too, so nobody waits minutes to be refused.
[ -z "$INSTALL" ] || refuse_if_open
cd "$(dirname "$0")"
npm --prefix ../../web run build
cargo build --release
TARGET=../../target/release
APP="$TARGET/GraderCraft.app"
VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$TARGET/gradercraft-desktop" "$APP/Contents/MacOS/GraderCraft"
cp icons/icon.icns "$APP/Contents/Resources/GraderCraft.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>GraderCraft</string>
  <key>CFBundleDisplayName</key><string>GraderCraft</string>
  <key>CFBundleIdentifier</key><string>org.gradercraft.desktop</string>
  <key>CFBundleExecutable</key><string>GraderCraft</string>
  <key>CFBundleIconFile</key><string>GraderCraft</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSAppTransportSecurity</key>
  <dict><key>NSAllowsLocalNetworking</key><true/></dict>
</dict>
</plist>
PLIST
# Ad-hoc signature: enough to run on this Mac; distribution needs a real one.
codesign --force --sign - "$APP"
echo "Built $APP"

if [ -n "$INSTALL" ]; then
  # Copied and checked beside the old app first, so a failed copy leaves the
  # old one working.
  NEW="$INSTALLED.new"
  trap 'rm -rf "$NEW"' EXIT
  rm -rf "$NEW"
  ditto "$APP" "$NEW"
  codesign --verify "$NEW"
  refuse_if_open
  rm -rf "$INSTALLED"
  mv "$NEW" "$INSTALLED"
  echo "Installed $INSTALLED"
fi
