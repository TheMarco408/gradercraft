#!/bin/sh
# Give a Mac installer the usual disk icon. Tauri puts the app's own icon on
# the opened disk, which then looks like the installed app on the desktop, and
# it has no setting for this. The app inside keeps its icon.
# Usage: sh packaging/plain-disk-icon.sh <file.dmg>
# Run it before signing the .dmg: the file is written again, which would remove
# a signature.
set -eu
DMG=$1
WORK=$(mktemp -d)
cleanup() {
  hdiutil detach "$WORK/disk" -quiet 2>/dev/null || true
  rm -rf "$WORK"
}
trap cleanup EXIT

# An installer is compressed and read-only, so change a writable copy.
hdiutil convert "$DMG" -format UDRW -o "$WORK/open.dmg" -quiet
hdiutil attach "$WORK/open.dmg" -nobrowse -noautoopen -quiet -mountpoint "$WORK/disk"
rm -f "$WORK/disk/.VolumeIcon.icns"
# The mark that tells Finder to look for that icon.
xattr -d com.apple.FinderInfo "$WORK/disk" 2>/dev/null || true
hdiutil detach "$WORK/disk" -quiet
hdiutil convert "$WORK/open.dmg" -format UDZO -imagekey zlib-level=9 -o "$WORK/plain.dmg" -quiet
mv "$WORK/plain.dmg" "$DMG"
echo "The disk icon of $DMG is the usual one."
