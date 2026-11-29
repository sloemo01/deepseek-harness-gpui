#!/bin/sh
set -eu
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/streaming-autoscroll
ROOT=/tmp/dsh40-streaming-autoscroll
BIN=/Users/devin/dsh-fleet40-runtime/bin/dsh-gpui
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) launch" >> "$ART/runtime-timestamps.log"
DSH_DESKTOP_INSTANCE_DIR="$ROOT/instance" \
DSH_DESKTOP_PROJECT_DIR="$ROOT/project" \
DSH_HOME="$ROOT/dshhome" \
HOME="$ROOT/userhome" \
MOCK_STREAM_API_KEY=mock-key \
"$BIN" > "$ART/gpui-stdout.log" 2> "$ART/gpui-stderr.log" &
echo $! > "$ART/gpui.pid"
echo "pid=$(cat "$ART/gpui.pid")"
