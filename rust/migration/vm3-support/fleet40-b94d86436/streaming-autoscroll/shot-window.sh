#!/bin/sh
set -eu
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/streaming-autoscroll
name=$1
pid=$(cat "$ART/gpui.pid")
line=$(swift "$ART/find-window.swift" "$pid" 2>/dev/null | head -1)
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) window $line for $name" >> "$ART/runtime-timestamps.log"
id=$(printf '%s' "$line" | cut -d'|' -f1)
tmp="$ART/.shot-tmp.png"
ts=$(date -u +%Y-%m-%dT%H:%M:%SZ)
if [ -n "$id" ]; then screencapture -x -o -l"$id" "$tmp"; else screencapture -x -R160,190,1280,820 "$tmp" 2>/dev/null || screencapture -x "$tmp"; fi
sips -s format jpeg -s formatOptions 72 "$tmp" --out "$ART/$name.jpg" >/dev/null 2>&1 || mv "$tmp" "$ART/$name.png"
rm -f "$tmp"
echo "$ts screenshot $name.jpg" >> "$ART/runtime-timestamps.log"
