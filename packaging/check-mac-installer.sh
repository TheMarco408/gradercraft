#!/bin/sh
# Check a Mac installer the way a teacher uses it: open the .dmg, copy the app
# out, start it, and wait until its web app answers. It uses a server folder
# and a port of its own, so it never touches real courses.
# Usage: sh packaging/check-mac-installer.sh <file.dmg>
set -eu
DMG=$1
PORT=${GRADERCRAFT_CHECK_PORT:-8198}
WORK=$(mktemp -d)
APP_PID=

# Whatever happens, stop the app and take the disk image away again.
cleanup() {
  [ -z "$APP_PID" ] || kill "$APP_PID" 2>/dev/null || true
  hdiutil detach "$WORK/disk" -quiet 2>/dev/null || true
  rm -rf "$WORK"
}
trap cleanup EXIT

# Something already answering here would make the check pass for the wrong app.
if curl -s -o /dev/null "http://127.0.0.1:$PORT/"; then
  echo "Port $PORT is in use; set GRADERCRAFT_CHECK_PORT to another one." >&2
  exit 1
fi

hdiutil attach "$DMG" -nobrowse -readonly -quiet -mountpoint "$WORK/disk"
# The shortcut teachers drag the app onto.
[ -L "$WORK/disk/Applications" ]
# The opened disk must not look like the app (see plain-disk-icon.sh).
[ ! -e "$WORK/disk/.VolumeIcon.icns" ]
cp -R "$WORK/disk/GraderCraft.app" "$WORK/"

# Apple Silicon Macs refuse an app whose signature is broken.
codesign --verify --deep --strict "$WORK/GraderCraft.app"

GRADERCRAFT_SERVER_HOME="$WORK/home" GRADERCRAFT_DESKTOP_PORT="$PORT" \
  "$WORK/GraderCraft.app/Contents/MacOS/gradercraft-desktop" &
APP_PID=$!

tries=0
until curl -fs "http://127.0.0.1:$PORT/api/server" >/dev/null; do
  kill -0 "$APP_PID" 2>/dev/null || { echo "GraderCraft closed while starting." >&2; exit 1; }
  tries=$((tries + 1))
  [ "$tries" -lt 60 ] || { echo "GraderCraft did not answer within a minute." >&2; exit 1; }
  sleep 1
done
# Without the owner cookie the address answers with a redirect to the
# sign-in page, so follow it (-L); that page must be HTML too.
curl -fsL "http://127.0.0.1:$PORT/" | grep -qi "<html"
echo "The Mac installer works: GraderCraft started and its web app answered."
