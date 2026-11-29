#!/bin/sh
set -eu
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/streaming-autoscroll-residual
ROOT=/tmp/dsh44-streaming-autoscroll-residual
BIN=/Users/devin/dsh-fleet44-runtime/dsh-gpui
mkdir -p "$ROOT/instance" "$ROOT/project" "$ROOT/dshhome" "$ROOT/userhome"
cp "$ART/isolated-cordis.patch.yml.copy" "$ROOT/project/cordis.patch.yml"
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) launch" >> "$ART/runtime-timestamps.log"
DSH_DESKTOP_INSTANCE_DIR="$ROOT/instance" DSH_DESKTOP_PROJECT_DIR="$ROOT/project" DSH_HOME="$ROOT/dshhome" HOME="$ROOT/userhome" MOCK_STREAM_API_KEY=mock-key "$BIN" > "$ART/gpui-stdout.log" 2> "$ART/gpui-stderr.log" &
echo $! > "$ART/gpui.pid"
echo "pid=$(cat "$ART/gpui.pid")"
