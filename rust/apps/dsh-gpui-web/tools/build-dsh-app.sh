#!/bin/sh
# Assemble DSH.app: the native UI, the host, the Node runtime and the plugin
# payload, so the app never needs the source checkout or a first-run download.
#
#   build-dsh-app.sh <target-dir> <output-dir>
#
# <target-dir> holds dsh-native and dsh built with the `dist` profile (cargo
# build --profile dist --bin dsh-native --bin dsh); DSH_CARGO_PROFILE names
# another profile, such as release. <output-dir> receives DSH.app, ready
# for the packaging pipeline in package-dmg.sh. Node and the npm plugin
# closure are cached next to the script's work directory under .cache/.
set -eu

TARGET="${1:?target dir}"
PROFILE="${DSH_CARGO_PROFILE:-dist}"
OUT="${2:?output dir}"
NODE_VERSION="${DSH_NODE_VERSION:-v24.22.3-darwin-arm64}"
CLOSURE_VERSION="${DSH_NPM_CLOSURE_VERSION:-latest}"
CACHE="$(cd "$(dirname "$0")" && pwd)/.cache"
REPO="$(cd "$(dirname "$0")/../../../.." && pwd)"
APP="$OUT/DSH.app"
BUNDLE_ID="${DSH_BUNDLE_ID:-com.deepseek.dsh}"
APP_VERSION="${DSH_APP_VERSION:-0.2.3-alpha.2}"

case "$BUNDLE_ID" in
  *[!A-Za-z0-9.-]*|*..*|.*|*.)
    echo "invalid DSH_BUNDLE_ID: $BUNDLE_ID" >&2
    exit 2
    ;;
esac
case "$BUNDLE_ID" in
  *.*) ;;
  *)
    echo "DSH_BUNDLE_ID must be reverse-DNS: $BUNDLE_ID" >&2
    exit 2
    ;;
esac
case "$APP_VERSION" in
  *[!A-Za-z0-9.+-]*|'')
    echo "invalid DSH_APP_VERSION: $APP_VERSION" >&2
    exit 2
    ;;
esac

mkdir -p "$CACHE" "$APP/Contents/MacOS" "$APP/Contents/Resources"

# Node runtime: the official tarball, cached across builds.
node_dir="$CACHE/node-$NODE_VERSION"
if [ ! -x "$node_dir/bin/node" ]; then
  tmp="$CACHE/node-download"
  rm -rf "$tmp"; mkdir -p "$tmp"
  curl -fsSL "https://nodejs.org/dist/${NODE_VERSION%%-*}/node-$NODE_VERSION.tar.gz" -o "$tmp/node.tgz"
  tar -xzf "$tmp/node.tgz" -C "$tmp"
  rm -rf "$node_dir"
  mv "$tmp/node-$NODE_VERSION" "$node_dir"
  rm -rf "$tmp"
fi

# Plugin payload: the published npm product closure, cached per version.
closure="$CACHE/npm-closure-$CLOSURE_VERSION"
if [ ! -f "$closure/node_modules/@deepseek-ai/dsh/package.json" ]; then
  tmp="$CACHE/closure-install"
  rm -rf "$tmp"; mkdir -p "$tmp"
  (cd "$tmp" && echo '{ "name": "dsh-closure", "private": true }' > package.json && PATH="$node_dir/bin:$PATH" npm install "@deepseek-ai/dsh@$CLOSURE_VERSION" --no-audit --no-fund)
  rm -rf "$closure"
  mkdir -p "$closure"
  mv "$tmp/node_modules" "$closure/node_modules"
  rm -rf "$tmp"
fi

cp -c "$TARGET/$PROFILE/dsh-native" "$APP/Contents/MacOS/dsh-native"
cp -c "$TARGET/$PROFILE/dsh" "$APP/Contents/Resources/dsh"
rm -rf "$APP/Contents/Resources/runtime" "$APP/Contents/Resources/node_modules"
mkdir -p "$APP/Contents/Resources/runtime"
cp -c -R "$node_dir/bin" "$APP/Contents/Resources/runtime/bin"
cp -c -R "$node_dir/lib" "$APP/Contents/Resources/runtime/lib"
cp -c -R "$closure/node_modules" "$APP/Contents/Resources/node_modules"
web_dist="${DSH_WEB_DIST:-$REPO/apps/web/dist}"
if [ -f "$web_dist/index.html" ]; then
  rm -rf "$APP/Contents/Resources/web-dist"
  mkdir -p "$APP/Contents/Resources/web-dist"
  cp -c -R "$web_dist/." "$APP/Contents/Resources/web-dist"
fi
bridge_dist="$(dirname "$web_dist")/dist-gpui-bridge"
if [ -f "$bridge_dist/plugin-runtime.html" ]; then
  mkdir -p "$APP/Contents/Resources/web-dist/gpui"
  cp -c -R "$bridge_dist/." "$APP/Contents/Resources/web-dist/gpui"
fi

icon_source="${DSH_APP_ICON:-$REPO/apps/desktop/resources/icon-macos.png}"
if [ -f "$icon_source" ]; then
  iconset="$(mktemp -d /tmp/dsh-iconset.XXXXXX)/AppIcon.iconset"
  mkdir -p "$iconset"
  for spec in \
    "16 icon_16x16.png" \
    "32 icon_16x16@2x.png" \
    "32 icon_32x32.png" \
    "64 icon_32x32@2x.png" \
    "128 icon_128x128.png" \
    "256 icon_128x128@2x.png" \
    "256 icon_256x256.png" \
    "512 icon_256x256@2x.png" \
    "512 icon_512x512.png" \
    "1024 icon_512x512@2x.png"
  do
    set -- $spec
    sips -z "$1" "$1" "$icon_source" --out "$iconset/$2" >/dev/null
  done
  iconutil -c icns -o "$APP/Contents/Resources/AppIcon.icns" "$iconset"
  rm -rf "$(dirname "$iconset")"
fi

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleIdentifier</key>
	<string>$BUNDLE_ID</string>
	<key>CFBundleExecutable</key>
	<string>launch</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleName</key>
	<string>DeepSeek Harness</string>
	<key>CFBundleDisplayName</key>
	<string>DeepSeek Harness</string>
	<key>CFBundleVersion</key>
	<string>$APP_VERSION</string>
	<key>CFBundleShortVersionString</key>
	<string>$APP_VERSION</string>
	<key>CFBundleIconFile</key>
	<string>AppIcon</string>
	<key>CFBundleLocalizations</key>
	<array>
		<string>en</string>
		<string>zh_CN</string>
		<string>ja</string>
		<string>es</string>
		<string>fr</string>
		<string>de</string>
		<string>ru</string>
		<string>pt</string>
	</array>
	<key>LSApplicationCategoryType</key>
	<string>public.app-category.developer-tools</string>
	<key>LSMinimumSystemVersion</key>
	<string>13.0</string>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSMicrophoneUsageDescription</key>
	<string>DeepSeek Harness uses your microphone to transcribe speech into message drafts.</string>
</dict>
</plist>
PLIST

cat > "$APP/Contents/MacOS/launch" <<'LAUNCH'
#!/bin/sh
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
profile="$root/profile"
mkdir -p "$profile"
export DSH_DESKTOP_HOST="$here/../Resources/dsh"
export DSH_RUNTIME_DIR="$here/../Resources"
export DSH_NODE_EXECUTABLE="$here/../Resources/runtime/bin/node"
export DSH_HOME="$profile/home"
export DSH_DESKTOP_INSTANCE_DIR="$profile/instance"
export DSH_DESKTOP_USER_DATA_DIR="$profile/user-data"
export DSH_WEB_STATE_DIR="$root/profile-web/web-backend"
if nc -z 127.0.0.1 3080 2>/dev/null; then
  if [ ! -f "$profile/attach-3080" ]; then
    echo "dsh-web serves this store on :3080 but profile/attach-3080 is missing; not starting a second Host" >>"$profile/dsh-native.log"
    exit 1
  fi
  export DSH_NATIVE_ATTACH_URL=http://127.0.0.1:3080
  export DSH_NATIVE_ATTACH_COOKIE_FILE="$(cat "$profile/attach-3080")"
fi
i=0
while pgrep -f "DSH.app/Contents/.*Resources/dsh desktop-host" >/dev/null && [ $i -lt 20 ]; do
  sleep 0.5; i=$((i + 1))
done
exec "$here/dsh-native" >>"$profile/dsh-native.log" 2>&1
LAUNCH
chmod +x "$APP/Contents/MacOS/launch"
echo "assembled $APP"
