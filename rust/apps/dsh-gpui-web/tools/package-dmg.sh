#!/bin/sh
# Sign, layout, notarize and staple DSH.dmg as one pipeline.
#
#   package-dmg.sh <assembled-DSH.app> <output-DSH.dmg>
#   package-dmg.sh --dry-run <assembled-DSH.app> <output-DSH.dmg>
#
# Required environment for a real run:
#   DSH_SIGN_IDENTITY           Developer ID Application signing identity
#   DSH_NOTARY_KEYCHAIN_PROFILE notarytool keychain profile
# Optional:
#   DSH_SIGN_ENTITLEMENTS       replacement entitlements plist for the app and dsh-native
#   DSH_DMG_VOLUME_NAME         volume name (default: DeepSeek Harness)
#   DSH_NOTARY_TIMEOUT          notarytool wait timeout (default: 1h)
set -eu

DRY_RUN=0
if [ "${1:-}" = "--dry-run" ]; then
  DRY_RUN=1
  shift
fi
APP="${1:?path to assembled DSH.app}"
DMG="${2:?output dmg path}"
TOOLS="$(cd "$(dirname "$0")" && pwd)"

if [ "$DRY_RUN" -eq 1 ]; then
  python3 "$TOOLS/sign-dsh-app.py" \
    "$APP" \
    --identity 'Developer ID Application: dry run' \
    --dry-run
  echo "dry-run: would create the Finder-layout dmg at $DMG"
  echo 'dry-run: would sign the dmg, submit it with notarytool --wait, staple and validate it'
  exit 0
fi

: "${DSH_SIGN_IDENTITY:?set DSH_SIGN_IDENTITY to a Developer ID Application identity}"
: "${DSH_NOTARY_KEYCHAIN_PROFILE:?set DSH_NOTARY_KEYCHAIN_PROFILE from xcrun notarytool store-credentials}"

if [ -n "${DSH_SIGN_ENTITLEMENTS:-}" ]; then
  python3 "$TOOLS/sign-dsh-app.py" \
    "$APP" \
    --identity "$DSH_SIGN_IDENTITY" \
    --entitlements "$DSH_SIGN_ENTITLEMENTS"
else
  python3 "$TOOLS/sign-dsh-app.py" \
    "$APP" \
    --identity "$DSH_SIGN_IDENTITY"
fi

sh "$TOOLS/make-dmg.sh" "$APP" "$DMG"
codesign --force --sign "$DSH_SIGN_IDENTITY" --timestamp "$DMG"
codesign --verify --strict --verbose=2 "$DMG"
xcrun notarytool submit "$DMG" \
  --keychain-profile "$DSH_NOTARY_KEYCHAIN_PROFILE" \
  --wait \
  --timeout "${DSH_NOTARY_TIMEOUT:-1h}"
xcrun stapler staple "$DMG"
xcrun stapler validate "$DMG"
codesign --verify --deep --strict --verbose=2 "$APP"
spctl --assess --type execute --verbose=4 "$APP"
spctl --assess --type install --verbose=4 "$DMG"
echo "signed, notarized and stapled $DMG"
