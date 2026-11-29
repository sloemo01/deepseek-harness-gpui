lane: streaming-autoscroll-residual / fleet57-central4265
candidate: 4265dcaee0524760e053106a80a1dab890e3831f (direct central gpui-rust-rewrite snapshot)
baseline: fleet56 central71192adb8480ad4c6102f808a241edc620829e61
oracle: /Users/devin/repos/deepseek-harness @ 4b399c39a6d1479cd84ca591b4d7c88e24d38a96
generated: 2026-11-29T13:52Z (UTC approx)

== exact commands ==
git diff --stat 71192adb..4265dcae -- rust/crates/client/ui-chat rust/apps/dsh-gpui/src/main.rs   -> EMPTY (0 lines, byte-identical)
git diff 71192adb..4265dcae -- rust/crates/client/ui-core/src/chat/browser_transcript.rs       -> row-order tiebreak only (Turn rows sort before Surface rows at equal seq) + tests; no streaming/scroll semantics
git diff 71192adb..4265dcae -- rust/Cargo.lock | grep gpui                                       -> EMPTY; gpui crate pinned at 0.2.2 unchanged
git show 4265dcae:rust/crates/client/ui-chat/src/units/u115a/transcript.rs                       -> /tmp/f57sa/transcript.rs (3083 lines)
git show 4265dcae:rust/apps/dsh-gpui/src/main.rs                                                 -> /tmp/f57sa/main.rs (23199 lines)
git show 4265dcae:rust/crates/client/ui-chat/src/units/u116b/reasoning.rs                        -> /tmp/f57sa/reasoning.rs (322 lines)
sed extraction of decisive lines (below); oracle sed extraction of use-chat-reading.ts / use-scroll-follow.ts / use-chat-scroll.ts / ChatView.tsx
shasum -a 256 /Users/devin/dsh-fleet57-runtime/dsh{,-gpui} vs /Users/devin/dsh-fleet57-runtime/build-manifest.json

== inter-candidate diff relevance (71192adb -> 4265dcae) ==
Post-fleet56 candidate work (Web failed-turn context/error layout, browser time zone prompts, injected-context disclosures, oracle Bash request schema, live subagent tool descriptions, rooted session file paths, native desktop remote connection status/pairing, standalone file sandbox approvals, session-title projection) touches NONE of the decisive streaming/autoscroll files:
- rust/crates/client/ui-chat/** : ZERO diff lines
- rust/apps/dsh-gpui/src/main.rs : ZERO diff lines
- gpui crate: still registry gpui 0.2.2 (Cargo.lock unchanged); vendored source cache ~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/elements/list.rs is the exact compiled dependency
- browser_transcript.rs: only a seq-tiebreak ordering fix for turn vs turn-error rows; does not create/modify Row streaming or scroll behavior (different crate, ui-core browser projection for web host)

== decisive line verification at exact candidate 4265dcae (same line numbers as fleet56) ==

SA-1 residual: reasoning running state dropped
  transcript.rs:105-109  Row::Reasoning { seq, text, language } -- no status/running field (CONFIRMED sed 100-112)
  transcript.rs:597      browser projection constructs Row::Reasoning without status (CONFIRMED grep)
  transcript.rs:1714     reasoning_row_model(text, false, open, true) -- running HARD-CODED false (CONFIRMED sed 1705-1720)
  reasoning.rs:120-144   model supports running (latest_completed_paragraph_first_line) but never receives true (CONFIRMED sed 115-150)
  oracle packages/client/ui-chat/src/client/chat/ReasoningRow.tsx:64-72 + AssistantMarkdown.tsx:106-107 wire running

SA-2 residual: assistant streaming state discarded in production rendering
  transcript.rs:103      Row::Assistant carries streaming: bool (CONFIRMED sed 100-104)
  transcript.rs:593      streaming: row.status == "running" computed in browser projection (CONFIRMED grep)
  transcript.rs:2024-2035 render match arm 'Row::Assistant { text, .. }' discards streaming, markdown_document(text, None, cx) reparses complete source (CONFIRMED sed 2024-2045)
  oracle AssistantMarkdown.tsx:86-90,149 incremental frozen-block streaming rendering

SA-3 residual: row-count reset destroys released reader anchor
  main.rs:19952-19954    if self.transcript_list.item_count() != row_count { self.transcript_list.reset(row_count); } (CONFIRMED)
  gpui-0.2.2 list.rs:244-255 reset() sets logical_scroll_top = None -> bottom-pin sentinel (CONFIRMED sed 244-256)
  oracle use-chat-scroll.ts:100-108 tipChanged && followingTail path; navigation.reconcile() preserves reading position otherwise -- no blanket reset

SA-5 residual: pin release lacks oracle 25px tolerance
  gpui-0.2.2 list.rs:509-522 bottom pin kept ONLY if new_scroll_top == scroll_max exactly; else Some(ListOffset) (CONFIRMED sed 505-525)
  oracle use-chat-reading.ts:7 FOLLOW_THRESHOLD = 24; line 277 useScrollFollow(state.followingTail, FOLLOW_THRESHOLD + 1); use-scroll-follow.ts:66 nearBottom = |floor - top| <= threshold (CONFIRMED sed)

SA-6 residual: back-to-bottom visibility underreports release
  main.rs:19979-19987    scrolled_up = event.is_scrolled && event.visible_range.end < event.count (CONFIRMED grep)
  main.rs:20250          .when(self.transcript_scrolled_up, ...) gates affordance (CONFIRMED grep)
  oracle ChatView.tsx:306 {!scroll.followingTail && ...} -- shows for EVERY released-tail state (CONFIRMED grep)

SA-7 residual: back-to-bottom click does not restore bottom-owned following
  main.rs:20266-20273    click -> transcript_list.scroll_to_reveal_item(row_count - 1); transcript_scrolled_up = false (CONFIRMED grep lines 20269/20271)
  gpui-0.2.2 list.rs:360-389 scroll_to_reveal_item always computes/stores Some(offset) scroll_top, never restores None bottom sentinel (CONFIRMED sed 360-390)
  oracle use-chat-scroll.ts:193-197 returnToBottom -> reading.followTail() restores follow ownership (CONFIRMED sed)

== binary verification (fleet57 runtime) ==
manifest candidate_commit: 4265dcaee0524760e053106a80a1dab890e3831f  built_at: 2026-11-29T13:44:49.602918+00:00  build_exit: 0
dsh      sha256 09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5 == manifest MATCH  mtime 2026-11-29T05:44:49-0800
dsh-gpui sha256 7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0 == manifest MATCH  mtime 2026-11-29T05:44:49-0800
binary build time recorded: 2026-11-29T13:44:49Z (UTC)

== runtime lock ==
/tmp/dsh57-runtime-lock owned by lane=file-rwe-tools-residual pid=91684 acquired_at=2026-11-29T13:45:42Z at inspection time.
Runtime status: NOT LAUNCHED. Justification: static exact-candidate evidence is decisive for every defect in this lane -- the decisive files are byte-identical to the fleet56 candidate (zero diff lines), the external gpui dependency version is unchanged, and every defect is structural (missing field threading, hard-coded argument, exact-equality pin test, visibility predicate, click handler). No runtime interaction can produce oracle-parity behavior from this code. Launching the GUI would only re-confirm statically certain negatives while serializing against 39 other lanes.

== fleet45 overlap classification ==
SA-1 residual / SA-2 residual / SA-3 residual / SA-5 residual / SA-6 residual / SA-7 residual -- unchanged since fleet45/fleet55/fleet56.
SA-4 fixed-in-presence-only (control exists, semantics non-parity per SA-6/SA-7).
