#!/bin/sh
# Launcher for the released DeepSeek Harness GPUI bundle (Contents/MacOS/launch).
#
# dsh-native sets the same values itself (apps/dsh-native/src/bundle.rs) and runs
# this only to copy the profile of a release up to v0.1.3. Change both together.
#
# Data lives under ~/Library/Application Support/DeepSeek Harness GPUI and the
# log under ~/Library/Logs/DeepSeek Harness GPUI. Releases up to v0.1.3 kept
# both beside the app (for /Applications/DSH.app: /Applications/profile and
# /Applications/profile-web); the first launch copies that data across once
# and leaves the old folders untouched as a backup.
here="$(cd "$(dirname "$0")" && pwd)"
legacy="$(cd "$here/../../.." && pwd)"

if [ -n "${HOME:-}" ]; then
  support="$HOME/Library/Application Support/DeepSeek Harness GPUI"
  log_dir="$HOME/Library/Logs/DeepSeek Harness GPUI"
else
  support="$legacy"
  log_dir="$legacy/profile"
fi
mkdir -p "$log_dir" 2>/dev/null || log_dir="${TMPDIR:-/tmp}"
log="$log_dir/dsh-native.log"

# One-time migration. The copy is staged and renamed into place, so an
# interrupted copy is retried on the next launch instead of half-used. The
# instance directory (socket and lock) is per run and is not copied.
if [ "$support" != "$legacy" ] && [ ! -e "$support" ] && [ -d "$legacy/profile/home" ]; then
  stage="$support.migrating"
  rm -rf "$stage"
  if mkdir -p "$stage/profile" \
    && cp -Rp "$legacy/profile/home" "$stage/profile/home" 2>>"$log" \
    && { [ ! -d "$legacy/profile/user-data" ] || cp -Rp "$legacy/profile/user-data" "$stage/profile/user-data" 2>>"$log"; } \
    && { [ ! -d "$legacy/profile-web" ] || cp -Rp "$legacy/profile-web" "$stage/profile-web" 2>>"$log"; } \
    && mv "$stage" "$support"; then
    echo "dsh launch: copied profile from $legacy/profile to $support (the old folders are kept)" >>"$log"
  else
    rm -rf "$stage"
    echo "dsh launch: profile copy from $legacy/profile failed; using the old location this run" >>"$log"
    support="$legacy"
  fi
fi

profile="$support/profile"
mkdir -p "$profile"
export DSH_DESKTOP_HOST="$here/../Resources/dsh"
export DSH_RUNTIME_DIR="$here/../Resources"
export DSH_NODE_EXECUTABLE="$here/../Resources/runtime/bin/node"
# The plugin version gate compares bundles with the DSH version. Report the
# version of the shipped package closure, as the oracle does, not the version
# compiled into the host.
runtime_version="$(sed -n 's/^  "version": "\(.*\)",$/\1/p' "$here/../Resources/node_modules/@deepseek-ai/dsh/package.json" | head -n 1)"
[ -n "$runtime_version" ] && export DSH_RUNTIME_VERSION="$runtime_version"
export DSH_HOME="$profile/home"
export DSH_DESKTOP_INSTANCE_DIR="$profile/instance"
export DSH_DESKTOP_USER_DATA_DIR="$profile/user-data"
export DSH_WEB_STATE_DIR="$support/profile-web/web-backend"
if nc -z 127.0.0.1 3080 2>/dev/null; then
  if [ ! -f "$profile/attach-3080" ]; then
    echo "dsh-web serves this store on :3080 but profile/attach-3080 is missing; not starting a second Host" >>"$log"
    exit 1
  fi
  export DSH_NATIVE_ATTACH_URL=http://127.0.0.1:3080
  export DSH_NATIVE_ATTACH_COOKIE_FILE="$(cat "$profile/attach-3080")"
fi
i=0
while pgrep -f "DSH.app/Contents/.*Resources/dsh desktop-host" >/dev/null && [ $i -lt 20 ]; do
  sleep 0.5; i=$((i + 1))
done
# Large blocks go back to the system when freed. macOS otherwise keeps them,
# tens of megabytes while a reply streams.
export MallocLargeCache="${MallocLargeCache:-0}"
exec "$here/dsh-native" >>"$log" 2>&1
