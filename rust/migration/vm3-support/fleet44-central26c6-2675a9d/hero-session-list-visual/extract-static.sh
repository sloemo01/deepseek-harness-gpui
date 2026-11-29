#!/bin/bash
set -euo pipefail
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/hero-session-list-visual
RUST=/Users/devin/repos/deepseek-harness-gpui
ORACLE=/Users/devin/repos/deepseek-harness
COMMIT=2675a9da7b56bebc9de1c7531ad02a036ac1b2b1
extract_rust() { local path=$1 start=$2 end=$3 out=$4; { echo "# exact candidate $COMMIT:$path lines $start-$end"; git -C "$RUST" show "$COMMIT:$path" | nl -ba | sed -n "${start},${end}p"; } > "$ART/sources/$out"; }
extract_oracle() { local path=$1 start=$2 end=$3 out=$4; { echo "# oracle $(git -C "$ORACLE" rev-parse HEAD):$path lines $start-$end"; nl -ba "$ORACLE/$path" | sed -n "${start},${end}p"; } > "$ART/sources/$out"; }
extract_rust rust/apps/dsh-gpui/src/main.rs 19466 19552 rust-main-hero-placement.txt
extract_rust rust/crates/client/ui-conversation/src/units/u117c/hero.rs 160 194 rust-hero-row-helper.txt
extract_rust rust/crates/client/ui-agent-preset/src/units/u154a/views.rs 333 431 rust-agent-preset-seat-view.txt
extract_rust rust/crates/client/ui-agent-preset/src/units/u154a/style.rs 33 47 rust-agent-preset-seat-style.txt
extract_rust rust/crates/client/ui-workspace/src/units/u165c/view.rs 247 386 rust-workspace-status-time.txt
extract_rust rust/crates/client/ui-workspace/src/units/u165c/view.rs 1288 1552 rust-session-row.txt
extract_rust rust/crates/client/ui-workspace/src/units/u165c/view.rs 2008 2034 rust-workspace-triangle.txt
extract_rust rust/crates/client/ui-workspace/src/units/u165c/view.rs 2748 2784 rust-flat-body.txt
extract_rust rust/crates/client/ui-workspace/src/units/u165c/view.rs 2998 3059 rust-activity-marker.txt
extract_rust rust/crates/client/ui-workspace/src/units/u165c/view.rs 3140 3144 rust-view-ring-inset.txt
extract_rust rust/crates/client/ui-core/src/layout/metrics.rs 1 20 rust-core-metrics.txt
extract_oracle packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx 123 147 oracle-hero-composition.txt
extract_oracle packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css 680 710 oracle-hero-css.txt
extract_oracle packages/client/ui-agent-preset/src/client/AgentPresetSeat.tsx 162 203 oracle-agent-preset-seat.txt
extract_oracle packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css 1 62 oracle-agent-preset-seat-css.txt
extract_oracle packages/client/ui-workspace/src/client/rows/Rows.tsx 55 90 oracle-time-label.txt
extract_oracle packages/client/ui-workspace/src/client/rows/Rows.tsx 210 245 oracle-workspace-triangle.txt
extract_oracle packages/client/ui-workspace/src/client/rows/Rows.tsx 287 370 oracle-session-statuses.txt
extract_oracle packages/client/ui-workspace/src/client/rows/Rows.tsx 650 678 oracle-session-trailing-actions.txt
extract_oracle packages/client/ui-workspace/src/client/rows/Rows.module.css 1 16 oracle-row-base-css.txt
extract_oracle packages/client/ui-workspace/src/client/rows/Rows.module.css 122 140 oracle-session-row-css.txt
extract_oracle packages/client/ui-workspace/src/client/rows/Rows.module.css 253 335 oracle-row-actions-css.txt
extract_oracle packages/client/ui-primitives/src/StateDot.tsx 36 77 oracle-statedot.txt
extract_oracle packages/client/ui-primitives/src/StateDot.module.css 1 83 oracle-statedot-css.txt
extract_oracle packages/client/ui-primitives/src/icons/artwork.ts 40 43 oracle-icon-artwork-sizes.txt
cp /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/hero-session-list-geometry/oracle-S-O-01-workspace-row-hover.png "$ART/screenshots/oracle-reference-workspace-row.png"
{
 echo "extracted_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
 echo "candidate_commit=$COMMIT"
 echo "candidate_commit_time=$(git -C "$RUST" show -s --format=%cI "$COMMIT")"
 echo "oracle_head=$(git -C "$ORACLE" rev-parse HEAD)"
 echo "oracle_commit_time=$(git -C "$ORACLE" show -s --format=%cI HEAD)"
 echo "oracle_reference_sha256=$(shasum -a 256 "$ART/screenshots/oracle-reference-workspace-row.png" | awk '{print $1}')"
 sips -g pixelWidth -g pixelHeight "$ART/screenshots/oracle-reference-workspace-row.png" 2>/dev/null | tr '\n' ' '; echo
} > "$ART/logs/static-extraction.log"
