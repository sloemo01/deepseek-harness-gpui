#!/bin/sh
set -eu
ART="/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/streaming-autoscroll"
RUST=/Users/devin/repos/deepseek-harness-gpui
ORACLE=/Users/devin/repos/deepseek-harness
COMMIT=b94d86436aaa20a324f00ddacd43788c1bc2ffb0
extract_git() {
  repo=$1; commit=$2; path=$3; start=$4; end=$5; out=$6
  git -C "$repo" show "$commit:$path" | nl -ba | sed -n "${start},${end}p" > "$ART/$out"
}
extract_worktree() {
  repo=$1; path=$2; start=$3; end=$4; out=$5
  nl -ba "$repo/$path" | sed -n "${start},${end}p" > "$ART/$out"
}
extract_git "$RUST" "$COMMIT" rust/apps/dsh-gpui/src/main.rs 4708 4722 rust-main-liststate-4708-4722.txt
extract_git "$RUST" "$COMMIT" rust/apps/dsh-gpui/src/main.rs 17132 17170 rust-main-reset-list-17132-17170.txt
extract_git "$RUST" "$COMMIT" rust/apps/dsh-gpui/src/main.rs 17380 17396 rust-main-scrollarea-17380-17396.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/units/u115a/transcript.rs 76 105 rust-row-enum-76-105.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/units/u115a/transcript.rs 517 535 rust-browser-projection-517-535.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/units/u115a/transcript.rs 1489 1510 rust-reasoning-adapter-1489-1510.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/units/u115a/transcript.rs 1754 1778 rust-assistant-render-1754-1778.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/browser.rs 53 110 rust-browser-event-53-110.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/browser.rs 892 1000 rust-browser-live-fold-892-1000.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/browser.rs 1161 1198 rust-browser-exact-rows-1161-1198.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/browser.rs 1649 1675 rust-browser-stream-fallback-1649-1675.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-core/src/scroll/mod.rs 1 260 rust-scroll-policy-port-1-260.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/units/u115b/scroll.rs 247 330 rust-content-commit-policy-247-330.txt
extract_worktree "$ORACLE" packages/client/ui-chat/src/client/chat/use-chat-scroll.ts 66 109 oracle-use-chat-scroll-66-109.txt
extract_worktree "$ORACLE" packages/client/ui-chat/src/client/chat/use-chat-scroll.ts 111 207 oracle-use-chat-scroll-111-207.txt
extract_worktree "$ORACLE" packages/client/ui-chat/src/client/chat/use-chat-reading.ts 73 197 oracle-use-chat-reading-73-197.txt
extract_worktree "$ORACLE" packages/client/ui-chat/src/client/chat/use-scroll-follow.ts 20 150 oracle-scroll-follow-20-150.txt
extract_worktree "$ORACLE" packages/client/ui-chat/src/client/chat/ChatView.tsx 240 318 oracle-chatview-tail-control-240-318.txt
extract_worktree "$ORACLE" packages/client/ui-chat/src/client/chat/ReasoningRow.tsx 13 89 oracle-reasoning-row-13-89.txt
extract_worktree "$ORACLE" packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx 96 152 oracle-assistant-markdown-96-152.txt
extract_worktree "$ORACLE" apps/web/tests/chat-scroll-contract.e2e.ts 1673 1735 oracle-test-streaming-scroll-cycle-1673-1735.txt
extract_worktree "$ORACLE" apps/web/tests/chat-scroll-contract.e2e.ts 1928 2000 oracle-test-fling-stream-1928-2000.txt
nl -ba /Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/elements/list.rs | sed -n '222,320p' > "$ART/gpui-liststate-222-320.txt"
nl -ba /Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/elements/list.rs | sed -n '500,590p' > "$ART/gpui-list-scroll-bottom-500-590.txt"
{
  echo "central_commit=$COMMIT"
  echo "oracle_head=$(git -C "$ORACLE" rev-parse HEAD)"
  echo "rust_origin=$(git -C "$RUST" rev-parse origin/gpui-rust-rewrite)"
  echo "extracted_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "gpui_crate=0.2.2 registry cache (build-dependency evidence only)"
} > "$ART/static-provenance.txt"
