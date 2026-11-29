#!/bin/sh
set -eu
OUT=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/streaming-autoscroll-residual
REPO=/Users/devin/repos/deepseek-harness-gpui
ORACLE=/Users/devin/repos/deepseek-harness
CAND=31fa71b4669701467269b310d760e99e69779a77
OLD=94dca89161d346718661593dcac0d0b06be36273
GPUI=/Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/elements/list.rs
mkdir -p "$OUT"
: > "$OUT/commands.txt"
run_extract() {
  name=$1; source_kind=$2; path=$3; range=$4
  echo "extract $name <= $source_kind:$path lines $range" >> "$OUT/commands.txt"
  if [ "$source_kind" = candidate ]; then
    git -C "$REPO" show "$CAND:$path" | nl -ba | sed -n "$range" > "$OUT/$name.txt"
  elif [ "$source_kind" = oracle ]; then
    nl -ba "$ORACLE/$path" | sed -n "$range" > "$OUT/$name.txt"
  elif [ "$source_kind" = gpui-registry ]; then
    nl -ba "$path" | sed -n "$range" > "$OUT/$name.txt"
  fi
}
# Candidate production transcript state/projection/rendering.
run_extract rust-row-enum candidate rust/crates/client/ui-chat/src/units/u115a/transcript.rs '79,104p'
run_extract rust-browser-projection candidate rust/crates/client/ui-chat/src/units/u115a/transcript.rs '543,566p'
run_extract rust-reasoning-adapter candidate rust/crates/client/ui-chat/src/units/u115a/transcript.rs '1619,1641p'
run_extract rust-render-rows candidate rust/crates/client/ui-chat/src/units/u115a/transcript.rs '1917,1933p'
run_extract rust-markdown-adapter candidate rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs '410,466p'
run_extract rust-primitive-settled-streaming candidate rust/crates/client/ui-primitives/src/units/u130c/markdown.rs '990,1145p'
# Candidate production shell scroll integration.
run_extract rust-main-liststate candidate rust/apps/dsh-gpui/src/main.rs '6208,6220p'
run_extract rust-main-reset-scrollhandler candidate rust/apps/dsh-gpui/src/main.rs '20030,20070p'
run_extract rust-main-back-bottom candidate rust/apps/dsh-gpui/src/main.rs '20296,20343p'
run_extract rust-backend-hardcoded-model-adapter candidate rust/apps/web/src/backend.rs '3095,3155p'
run_extract rust-turn-composition-nvidia candidate rust/crates/api/session-controller/src/units/u002/composer.rs '2094,2111p'
run_extract rust-list-scroll-area candidate rust/crates/ui-prelude/src/components.rs '220,266p'
# Exact gpui 0.2.2 dependency implementation selected by rust/Cargo.toml and Cargo.lock.
run_extract gpui-list-reset gpui-registry "$GPUI" '241,255p'
run_extract gpui-list-reveal gpui-registry "$GPUI" '359,389p'
run_extract gpui-list-scroll gpui-registry "$GPUI" '487,551p'
# TypeScript oracle contract.
run_extract oracle-use-chat-scroll oracle packages/client/ui-chat/src/client/chat/use-chat-scroll.ts '66,108p'
run_extract oracle-use-chat-scroll-return oracle packages/client/ui-chat/src/client/chat/use-chat-scroll.ts '180,202p'
run_extract oracle-chat-reading-threshold oracle packages/client/ui-chat/src/client/chat/use-chat-reading.ts '1,20p'
run_extract oracle-use-chat-reading oracle packages/client/ui-chat/src/client/chat/use-chat-reading.ts '150,197p'
run_extract oracle-scroll-follow oracle packages/client/ui-chat/src/client/chat/use-scroll-follow.ts '55,88p'
run_extract oracle-chatview-tail-control oracle packages/client/ui-chat/src/client/chat/ChatView.tsx '300,316p'
run_extract oracle-assistant-markdown oracle packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx '84,110p'
run_extract oracle-reasoning-row oracle packages/client/ui-chat/src/client/chat/ReasoningRow.tsx '55,78p'
run_extract oracle-test-streaming-scroll-cycle oracle apps/web/tests/chat-scroll-contract.e2e.ts '1700,1730p'
run_extract oracle-test-fling-stream oracle apps/web/tests/chat-scroll-contract.e2e.ts '1956,1990p'
# Exact mechanical checks.
{
  echo "cd $REPO"
  echo "git show $CAND:rust/apps/dsh-gpui/src/main.rs | grep -nE 'ChatChrome|following_tail|ChatReading|ScrollFollow|decide_content_scroll|render_chat|FOLLOW_THRESHOLD|returnToBottom|follow_tail'"
  git -C "$REPO" show "$CAND:rust/apps/dsh-gpui/src/main.rs" | grep -nE 'ChatChrome|following_tail|ChatReading|ScrollFollow|decide_content_scroll|render_chat|FOLLOW_THRESHOLD|returnToBottom|follow_tail' || true
  echo '--- streaming renderer consumers in production source ---'
  echo "git grep -n 'StreamingMarkdownRenderer' $CAND -- 'rust/**/*.rs'"
  git -C "$REPO" grep -n 'StreamingMarkdownRenderer' "$CAND" -- 'rust/**/*.rs' || true
  echo '--- relevant file diffs fleet45 candidate -> fleet46 candidate ---'
  echo "git diff --name-status $OLD $CAND -- relevant paths"
  git -C "$REPO" diff --name-status "$OLD" "$CAND" -- \
    rust/crates/client/ui-chat/src/units/u115a/transcript.rs \
    rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs \
    rust/crates/client/ui-primitives/src/units/u130c/markdown.rs \
    rust/crates/client/ui-chat/src/units/u116b/reasoning.rs \
    rust/crates/client/ui-core/src/scroll/mod.rs \
    rust/crates/client/ui-chat/src/units/u115a/scroll.rs \
    rust/crates/client/ui-chat/src/units/u115b/scroll.rs \
    rust/crates/client/ui-chat/src/units/u115a/view.rs \
    rust/crates/ui-prelude/src/components.rs || true
  echo '--- main.rs relevant diff lines ---'
  git -C "$REPO" diff "$OLD" "$CAND" -- rust/apps/dsh-gpui/src/main.rs | grep -E '^@@|transcript_list|scrolled_up|scroll_to_reveal|visible_range|markdown_document|Row::Reasoning' || true
  echo '--- gpui dependency selection ---'
  git -C "$REPO" show "$CAND:rust/Cargo.toml" | grep -n '^gpui = ' || true
  git -C "$REPO" show "$CAND:rust/Cargo.lock" | grep -n -A3 '^name = "gpui"' | head -8 || true
} > "$OUT/static-checks.log" 2>&1
{
  echo "candidate_commit=$CAND"
  echo "fleet45_candidate=$OLD"
  echo "oracle_path=$ORACLE"
  echo "oracle_head=$(git -C "$ORACLE" rev-parse HEAD)"
  echo "gpui_registry_source=$GPUI"
  echo "generated_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  for path in \
    rust/crates/client/ui-chat/src/units/u115a/transcript.rs \
    rust/apps/dsh-gpui/src/main.rs \
    rust/crates/client/ui-primitives/src/units/u130c/markdown.rs \
    rust/crates/ui-prelude/src/components.rs; do
    printf '%s candidate_sha256=' "$path"
    git -C "$REPO" show "$CAND:$path" | shasum -a 256 | awk '{print $1}'
  done
} > "$OUT/static-provenance.txt"
cp /Users/devin/dsh-fleet46-runtime/build-manifest.json "$OUT/build-manifest.snapshot.json"
{
  echo "verified_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  shasum -a 256 /Users/devin/dsh-fleet46-runtime/dsh /Users/devin/dsh-fleet46-runtime/dsh-gpui
  stat -f '%N mtime=%Sm size=%z' /Users/devin/dsh-fleet46-runtime/dsh /Users/devin/dsh-fleet46-runtime/dsh-gpui
} > "$OUT/binary-verification.txt"
