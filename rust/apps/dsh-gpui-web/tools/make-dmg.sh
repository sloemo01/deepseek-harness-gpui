#!/bin/sh
# Wrap an assembled DSH.app into DSH.dmg.
#
#   make-dmg.sh <app-path> <output-dmg>
#
# The dmg is unsigned; sign the app first when a signing identity is
# available (see pipeline doc: signing happens on a machine holding the
# Apple Development certificate).
set -eu

APP="${1:?path to DSH.app}"
DMG="${2:?output dmg path}"
STAGE="$(mktemp -d /tmp/dsh-dmg-stage.XXXXXX)"
trap 'rm -rf "$STAGE"' EXIT

cp -R "$APP" "$STAGE/DSH.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "DeepSeek Harness" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
echo "created $DMG"
