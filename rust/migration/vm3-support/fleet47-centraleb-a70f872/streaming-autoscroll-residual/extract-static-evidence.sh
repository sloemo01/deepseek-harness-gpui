#!/bin/sh
set -eu
OUT=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/streaming-autoscroll-residual
REPO=/Users/devin/repos/deepseek-harness-gpui
ORACLE=/Users/devin/repos/deepseek-harness
CAND=a70f8725f89a66a9ba425bb05e98adaf4003fe28
F45=94dca89161d346718661593dcac0d0b06be36273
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
# Exact-candidate production transcript state/projection/rendering.
run_extract rust-row-enum candidate rust/crates/client/ui-chat/src/units/u115a/transcript.rs '79,104p'
run_extract rust-browser-projection candidate rust/crates/client/ui-chat/src/units/u115a/transcript.rs '543,566p'
run_extract rust-reasoning-adapter candidate rust/crates/client/ui-chat/src/units/u115a/transcript.rs '1619,1641p'
run_extract rust-render-rows candidate rust/crates/client/ui-chat/src/units/u115a/transcript.rs '1917,1933p'
run_extract rust-markdown-adapter candidate rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs '425,447p'
run_extract rust-primitive-settled-streaming candidate rust/crates/client/ui-primitives/src/units/u130c/markdown.rs '1009,1075p'
run_extract rust-u116b-reasoning candidate rust/crates/client/ui-chat/src/units/u116b/reasoning.rs '96,135p'
# Exact-candidate production shell scroll integration.
run_extract rust-main-liststate candidate rust/apps/dsh-gpui/src/main.rs '6208,6220p'
run_extract rust-main-reset-scrollhandler candidate rust/apps/dsh-gpui/src/main.rs '20112,20153p'
run_extract rust-main-back-bottom candidate rust/apps/dsh-gpui/src/main.rs '20383,20426p'
run_extract rust-list-scroll-area candidate rust/crates/ui-prelude/src/components.rs '220,266p'
run_extract rust-backend-hardcoded-model-adapter candidate rust/apps/web/src/backend.rs '3238,3250p'
# Exact gpui 0.2.2 dependency implementation selected by rust/Cargo.toml and Cargo.lock.
run_extract gpui-list-reset gpui-registry "$GPUI" '241,255p'
run_extract gpui-list-reveal gpui-registry "$GPUI" '359,389p'
run_extract gpui-list-scroll gpui-registry "$GPUI" '495,551p'
# TypeScript oracle contract.
run_extract oracle-use-chat-scroll oracle packages/client/ui-chat/src/client/chat/use-chat-scroll.ts '80,108p'
run_extract oracle-use-chat-scroll-return oracle packages/client/ui-chat/src/client/chat/use-chat-scroll.ts '193,202p'
run_extract oracle-chat-reading-threshold oracle packages/client/ui-chat/src/client/chat/use-chat-reading.ts '1,20p'
run_extract oracle-chat-reading-constructor oracle packages/client/ui-chat/src/client/chat/use-chat-reading.ts '270,280p'
run_extract oracle-use-chat-reading oracle packages/client/ui-chat/src/client/chat/use-chat-reading.ts '150,190p'
run_extract oracle-scroll-follow oracle packages/client/ui-chat/src/client/chat/use-scroll-follow.ts '55,72p'
run_extract oracle-chatview-tail-control oracle packages/client/ui-chat/src/client/chat/ChatView.tsx '300,316p'
run_extract oracle-assistant-markdown oracle packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx '80,110p'
run_extract oracle-assistant-markdown-root oracle packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx '145,151p'
run_extract oracle-reasoning-row oracle packages/client/ui-chat/src/client/chat/ReasoningRow.tsx '60,73p'
run_extract oracle-markdown-text oracle packages/client/ui-primitives/src/markdown/MarkdownText.tsx '189,218p'
run_extract oracle-test-streaming-scroll-cycle oracle apps/web/tests/chat-scroll-contract.e2e.ts '1700,1730p'
run_extract oracle-test-fling-stream oracle apps/web/tests/chat-scroll-contract.e2e.ts '1956,1990p'
# Exact mechanical checks.
{
  echo "cd $REPO"
  echo "candidate=$CAND fleet45_baseline=$F45"
  echo '--- richer scroll architecture in production shell (empty means absent) ---'
  echo "git show $CAND:rust/apps/dsh-gpui/src/main.rs | grep -nE 'ChatChrome|following_tail|ChatReading|ScrollFollow|decide_content_scroll|render_chat|FOLLOW_THRESHOLD|returnToBottom|follow_tail'"
  git -C "$REPO" show "$CAND:rust/apps/dsh-gpui/src/main.rs" | grep -nE 'ChatChrome|following_tail|ChatReading|ScrollFollow|decide_content_scroll|render_chat|FOLLOW_THRESHOLD|returnToBottom|follow_tail' || true
  echo '--- streaming renderer consumers in production source ---'
  echo "git grep -n 'StreamingMarkdownRenderer' $CAND -- 'rust/**/*.rs'"
  git -C "$REPO" grep -n 'StreamingMarkdownRenderer' "$CAND" -- 'rust/**/*.rs' || true
  echo '--- relevant file diffs fleet45 baseline -> fleet47 candidate ---'
  git -C "$REPO" diff --name-status "$F45" "$CAND" -- \
    rust/crates/client/ui-chat/src/units/u115a/transcript.rs \
    rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs \
    rust/crates/client/ui-primitives/src/units/u130c/markdown.rs \
    rust/crates/client/ui-chat/src/units/u116b/reasoning.rs \
    rust/crates/client/ui-chat/src/browser.rs \
    rust/crates/client/ui-core/src/scroll/mod.rs \
    rust/crates/client/ui-chat/src/units/u115a/scroll.rs \
    rust/crates/client/ui-chat/src/units/u115b/scroll.rs \
    rust/crates/client/ui-chat/src/units/u115a/view.rs \
    rust/crates/ui-prelude/src/components.rs \
    rust/apps/dsh-gpui/src/main.rs || true
  echo '--- byte identities fleet45 baseline vs fleet47 candidate ---'
  for path in \
    rust/crates/client/ui-chat/src/units/u115a/transcript.rs \
    rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs \
    rust/crates/client/ui-chat/src/units/u116b/reasoning.rs \
    rust/crates/client/ui-chat/src/browser.rs \
    rust/crates/client/ui-primitives/src/units/u130c/markdown.rs \
    rust/crates/ui-prelude/src/components.rs \
    rust/apps/dsh-gpui/src/main.rs; do
    oldhash=$(git -C "$REPO" show "$F45:$path" 2>/dev/null | shasum -a 256 | awk '{print $1}')
    newhash=$(git -C "$REPO" show "$CAND:$path" 2>/dev/null | shasum -a 256 | awk '{print $1}')
    if [ "$oldhash" = "$newhash" ]; then same=true; else same=false; fi
    echo "$path identical=$same fleet45_sha256=$oldhash candidate_sha256=$newhash"
  done
  echo '--- exact behavior operations preserved in changed main.rs ---'
  python3 - <<'PY'
import subprocess
repo='/Users/devin/repos/deepseek-harness-gpui'
old='94dca89161d346718661593dcac0d0b06be36273'; new='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
path='rust/apps/dsh-gpui/src/main.rs'
def show(c): return subprocess.check_output(['git','-C',repo,'show',f'{c}:{path}'],text=True)
so=show(old); sn=show(new)
subs=[
 ('row-count-reset','if self.transcript_list.item_count() != row_count {\n                self.transcript_list.reset(row_count);\n            }'),
 ('visibility-release-expression','let scrolled_up = event.is_scrolled && event.visible_range.end < event.count;'),
 ('click-reveal','this.transcript_list\n                                                .scroll_to_reveal_item(row_count - 1);'),
 ('click-hide','this.transcript_scrolled_up = false;'),
 ('visibility-gate','.when(self.transcript_scrolled_up, |container| {'),
]
for name,sub in subs:
 print(f'{name}: fleet45_count={so.count(sub)} candidate_count={sn.count(sub)} exact_preserved={sub in so and sub in sn}')
PY
  echo '--- gpui dependency selection ---'
  git -C "$REPO" show "$CAND:rust/Cargo.toml" | grep -n '^gpui = ' || true
  git -C "$REPO" show "$CAND:rust/Cargo.lock" | grep -n -A3 '^name = "gpui"' | head -8 || true
} > "$OUT/static-checks.log" 2>&1
{
  echo "candidate_commit=$CAND"
  echo "fleet45_baseline=$F45"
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
cp /Users/devin/dsh-fleet47-runtime/build-manifest.json "$OUT/build-manifest.snapshot.json"
{
  echo "verified_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  shasum -a 256 /Users/devin/dsh-fleet47-runtime/dsh /Users/devin/dsh-fleet47-runtime/dsh-gpui
  stat -f '%N mtime=%Sm size=%z' /Users/devin/dsh-fleet47-runtime/dsh /Users/devin/dsh-fleet47-runtime/dsh-gpui
} > "$OUT/binary-verification.txt"
chmod +x "$OUT/extract-static-evidence.sh"
