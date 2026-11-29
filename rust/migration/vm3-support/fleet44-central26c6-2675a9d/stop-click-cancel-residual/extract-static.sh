#!/bin/sh
set -eu
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/stop-click-cancel-residual
RUST=/Users/devin/repos/deepseek-harness-gpui
TS=/Users/devin/repos/deepseek-harness
C=2675a9da7b56bebc9de1c7531ad02a036ac1b2b1
extract_rust() { f=$1; r=$2; out=$3; { echo "--- $f $r @ $C"; git -C "$RUST" show "$C:$f" | nl -ba | sed -n "${r}p"; } > "$ART/static/$out"; }
extract_ts() { f=$1; r=$2; out=$3; { echo "--- $f $r @ $(git -C "$TS" rev-parse HEAD)"; nl -ba "$TS/$f" | sed -n "${r}p"; } > "$ART/static/$out"; }
extract_rust rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs 150,245 rust-input-derive.txt
extract_rust rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs 725,742 rust-input-primary-click.txt
extract_rust rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs 1194,1264 rust-stop-buttons.txt
extract_rust rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs 854,892 rust-toast-render.txt
extract_rust rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs 1,126 rust-prompt-error-port.txt
extract_rust rust/apps/dsh-gpui/src/main.rs 13336,13384 rust-cancel-shell.txt
extract_rust rust/apps/dsh-gpui/src/main.rs 18840,18898 rust-composer-facts.txt
extract_rust rust/apps/dsh-gpui/src/main.rs 19772,19790 rust-transcript-error-row.txt
extract_rust rust/crates/api/session-controller/src/units/u003/session.rs 608,633 rust-object-cancel.txt
extract_rust rust/crates/api/session-controller/src/units/u002/commands.rs 858,880 rust-host-cancel.txt
extract_rust rust/crates/core/agent/src/live.rs 980,1008 rust-agent-cancel.txt
extract_ts packages/client/ui-conversation/src/client/skeleton/InputBar.tsx 60,141 oracle-input-prompt-error.txt
extract_ts packages/client/ui-conversation/src/client/skeleton/InputBar.tsx 366,407 oracle-primary-stop.txt
extract_ts packages/client/ui-conversation/src/client/skeleton/InputBar.tsx 437,447 oracle-toast-render.txt
extract_ts packages/client/ui-conversation/src/client/skeleton/InputBar.tsx 548,560 oracle-independent-stop.txt
extract_ts packages/client/ui-conversation/src/client/apply.ts 262,266 oracle-stop-apply.txt
extract_ts packages/client/ui-conversation/src/client/service.ts 553,558 oracle-service-cancel.txt
extract_ts packages/api/session-controller/src/client/sessions/session.ts 371,388 oracle-object-cancel.txt
extract_ts packages/api/session-controller/src/commands.ts 523,541 oracle-host-cancel.txt
{
 echo 'candidate rust/apps prompt_error/promptError references:'
 git -C "$RUST" grep -n -E 'prompt_error|promptError' "$C" -- rust/apps 2>&1 || true
 echo 'candidate rust/apps toast references near composer facts:'
 git -C "$RUST" grep -n -E 'toast:' "$C" -- rust/apps/dsh-gpui/src/main.rs 2>&1 || true
} > "$ART/static/rust-apps-prompt-error-consumers.txt"
