#!/bin/sh
set -eu
ART="/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/streaming-autoscroll-residual"
RUST=/Users/devin/repos/deepseek-harness-gpui
ORACLE=/Users/devin/repos/deepseek-harness
COMMIT=2675a9da7b56bebc9de1c7531ad02a036ac1b2b1
extract_git() {
  repo=$1; commit=$2; path=$3; start=$4; end=$5; out=$6
  git -C "$repo" show "$commit:$path" | nl -ba | sed -n "${start},${end}p" > "$ART/$out"
}
extract_worktree() {
  repo=$1; path=$2; start=$3; end=$4; out=$5
  nl -ba "$repo/$path" | sed -n "${start},${end}p" > "$ART/$out"
}
extract_git "$RUST" "$COMMIT" rust/apps/dsh-gpui/src/main.rs 6024 6038 rust-main-liststate-6024-6038.txt
extract_git "$RUST" "$COMMIT" rust/apps/dsh-gpui/src/main.rs 19790 19832 rust-main-reset-scrollhandler-19790-19832.txt
extract_git "$RUST" "$COMMIT" rust/apps/dsh-gpui/src/main.rs 20055 20110 rust-main-back-bottom-20055-20110.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/units/u115a/transcript.rs 80 103 rust-row-enum-80-103.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/units/u115a/transcript.rs 267 286 rust-push-blocks-267-286.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/units/u115a/transcript.rs 405 418 rust-streaming-fallback-405-418.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/units/u115a/transcript.rs 545 563 rust-browser-projection-545-563.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/units/u115a/transcript.rs 1620 1642 rust-reasoning-adapter-1620-1642.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/units/u115a/transcript.rs 1910 1938 rust-render-rows-1910-1938.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/units/u115a/assistant.rs 115 230 rust-assistant-policy-115-230.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/units/u115a/assistant.rs 272 325 rust-assistant-render-272-325.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/units/u115a/view.rs 1780 1952 rust-u115a-view-tail-1780-1952.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/browser.rs 53 110 rust-browser-event-53-110.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/browser.rs 892 1000 rust-browser-live-fold-892-1000.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/browser.rs 1161 1198 rust-browser-exact-rows-1161-1198.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-chat/src/browser.rs 1649 1675 rust-browser-stream-fallback-1649-1675.txt
extract_git "$RUST" "$COMMIT" rust/crates/client/ui-core/src/scroll/mod.rs 188 330 rust-scroll-policy-port-188-330.txt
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
nl -ba /Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/elements/list.rs | sed -n '359,389p' > "$ART/gpui-list-reveal-359-389.txt"
nl -ba /Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/elements/list.rs | sed -n '478,551p' > "$ART/gpui-list-visible-scroll-478-551.txt"
{
  echo "candidate_commit=$COMMIT"
  echo "oracle_head=$(git -C "$ORACLE" rev-parse HEAD)"
  echo "extracted_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "gpui_crate=0.2.2 registry cache (same version resolved by candidate rust/Cargo.lock)"
  echo "gpui_list_sha256=$(shasum -a 256 /Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/elements/list.rs | awk '{print $1}')"
} > "$ART/static-provenance.txt"
# MarkdownText/render oracle extracts were also materialized in the artifact as
# oracle-markdown-text-155-218.txt and oracle-markdown-render-451-705.txt.
# Materialized after follow-up oracle-threshold review:
# nl -ba "$ORACLE/packages/client/ui-chat/src/client/chat/use-chat-reading.ts" | sed -n '1,25p;270,285p' > "$OUT/oracle-chat-reading-threshold-1-285.txt"
