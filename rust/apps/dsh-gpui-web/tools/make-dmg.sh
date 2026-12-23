#!/bin/sh
# Wrap an assembled DSH.app into a drag-install DSH.dmg with a deterministic
# Finder layout: DSH.app on the left, /Applications on the right.
#
#   make-dmg.sh <app-path> <output-dmg>
#
# The dmg itself is unsigned here; package-dmg.sh signs and notarizes it.
set -eu

APP="${1:?path to DSH.app}"
DMG="${2:?output dmg path}"
VOLUME="${DSH_DMG_VOLUME_NAME:-DeepSeek Harness}"

[ -n "$VOLUME" ] || { echo 'volume name must not be empty' >&2; exit 2; }
[ -d "$APP" ] || { echo "missing app: $APP" >&2; exit 2; }
[ -e "$DMG" ] && rm -f "$DMG"

STAGE="$(mktemp -d /tmp/dsh-dmg-stage.XXXXXX)"
WORK="$(mktemp -d /tmp/dsh-dmg-work.XXXXXX)"
MOUNT_POINT=""
MOUNTED=""
cleanup() {
  if [ -n "$MOUNTED" ]; then
    hdiutil detach "$MOUNT_POINT" -force >/dev/null 2>&1 || true
  fi
  rm -rf "$STAGE" "$WORK"
}
trap cleanup EXIT INT TERM

if ! cp -c -R "$APP" "$STAGE/DSH.app" 2>/dev/null; then
  rm -rf "$STAGE/DSH.app"
  ditto "$APP" "$STAGE/DSH.app"
fi
ln -s /Applications "$STAGE/Applications"

hdiutil create \
  -volname "$VOLUME" \
  -srcfolder "$STAGE" \
  -ov \
  -format UDRW \
  "$WORK/layout.dmg" >/dev/null
hdiutil attach "$WORK/layout.dmg" -noverify -plist >"$WORK/attach.plist"
MOUNT_POINT="$(python3 - "$WORK/attach.plist" <<'PYATTACH'
import plistlib
import sys
with open(sys.argv[1], "rb") as file:
    entities = plistlib.load(file).get("system-entities", [])
for entity in entities:
    mount_point = entity.get("mount-point")
    if mount_point:
        print(mount_point)
        break
PYATTACH
)"
[ -n "$MOUNT_POINT" ] || { echo 'could not determine dmg mount point' >&2; exit 1; }
MOUNTED=1

cat >"$WORK/layout.applescript" <<'APPLESCRIPT'
on run argv
  set volume_name to item 1 of argv
  tell application "Finder"
    tell disk volume_name
      open
      set current view of container window to icon view
      set toolbar visible of container window to false
      set statusbar visible of container window to false
      set bounds of container window to {400, 100, 1060, 520}
      set view_options to icon view options of container window
      set arrangement of view_options to not arranged
      set icon size of view_options to 128
      set position of item "DSH.app" of container window to {170, 205}
      set position of item "Applications" of container window to {490, 205}
      close
      open
      update without registering applications
    end tell
  end tell
end run
APPLESCRIPT
/usr/bin/osascript "$WORK/layout.applescript" "$VOLUME"

sync
hdiutil detach "$MOUNT_POINT" -quiet
MOUNTED=""
hdiutil convert -format ULMO -ov -o "$DMG" "$WORK/layout.dmg" >/dev/null
hdiutil verify "$DMG" >/dev/null
echo "created $DMG"
