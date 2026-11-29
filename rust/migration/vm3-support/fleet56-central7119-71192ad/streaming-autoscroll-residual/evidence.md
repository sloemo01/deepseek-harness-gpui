lane: streaming-autoscroll-residual / fleet56-central7119
candidate: 71192adb8480ad4c6102f808a241edc620829e61 (Align standalone system prompt and Plugins action presentation)
baseline: fleet55 central973e20525b92dc7cd03d9f693c4dac30531dc9eb
generated: 2026-11-29T13:08:54Z

== exact commands ==
git diff --stat 973e2052..71192adb -- rust/crates/client/ui-chat rust/apps/dsh-gpui/src/main.rs
git diff 973e2052..71192adb -- gpui-0.2.2/src/elements/list.rs markdown_view.rs u130c/markdown.rs  (EMPTY: unchanged)
git show 71192adb:rust/apps/dsh-gpui/src/main.rs | grep/sed extraction
git show 71192adb:rust/crates/client/ui-chat/src/units/u115a/transcript.rs
git show 71192adb:rust/crates/client/ui-chat/src/units/u116b/reasoning.rs
shasum -a 256 /Users/devin/dsh-fleet56-runtime/dsh{,-gpui} vs build-manifest.json

== inter-candidate diff relevance (973e2052 -> 71192adb) ==
main.rs: +106/-? question-reply copy feedback, remote-connection settings row, test fixes -- NO scroll/streaming changes
transcript.rs: +18 QuestionReplyInteraction copy plumbing only -- assistant/reasoning render arms unchanged
reasoning.rs: +132/-43 Think row disclosure glyph + compact markdown body parity -- reasoning_row_model signature/running semantics unchanged; production caller still passes running=false
gpui-0.2.2 list.rs, markdown_view.rs, u130c/markdown.rs: byte-identical (no diff)

== SA-1 residual: reasoning running state dropped ==
candidate transcript.rs:105-109 Row::Reasoning { seq, text, language } -- no status/running field
candidate transcript.rs:597-601 browser projection constructs Row::Reasoning without status
candidate transcript.rs:1714 reasoning_row_model(text, false, open, true) -- running HARD-CODED false in production
candidate reasoning.rs:120-144 model supports running (latest_completed_paragraph_first_line) but never receives true
oracle ReasoningRow.tsx:64-67 summaryText = running ? latestCompletedParagraphFirstLine : firstLine; data-streaming shimmer
oracle AssistantMarkdown.tsx:106 running={streaming && i === last} -- oracle wires running; candidate drops it

== SA-2 residual: assistant streaming state discarded in production rendering ==
candidate transcript.rs:103 Row::Assistant carries streaming: bool
candidate transcript.rs:597 streaming: row.status == "running" is computed in browser projection
candidate transcript.rs:2024-2035 render match arm 'Row::Assistant { text, .. }' discards streaming; markdown_document(text, None, cx) reparses complete source
oracle AssistantMarkdown.tsx:86-90,149 incremental frozen-block streaming rendering

== SA-3 residual: row-count reset destroys released reader anchor ==
candidate main.rs:19952-19954 'if self.transcript_list.item_count() != row_count { self.transcript_list.reset(row_count); }'
gpui-0.2.2 list.rs:244-255 reset() sets logical_scroll_top = None -> bottom-pin sentinel; scroll events dropped
oracle use-chat-scroll.ts:100-108 contentCommitted/reconcile path preserves reading position; no blanket reset

== SA-5 residual: pin release lacks oracle 25px tolerance ==
gpui-0.2.2 list.rs:509-522 (unchanged): bottom pin kept ONLY if new_scroll_top == scroll_max exactly; any smaller scroll writes Some(ListOffset)
oracle use-chat-reading.ts:7 FOLLOW_THRESHOLD = 24; use-scroll-follow.ts:66 nearBottom = |floor - top| <= threshold

== SA-6 residual: back-to-bottom visibility underreports release ==
candidate main.rs:19979-19987 scroll handler: scrolled_up = event.is_scrolled && event.visible_range.end < event.count
candidate main.rs:20250 .when(self.transcript_scrolled_up, ...) gates the affordance
oracle ChatView.tsx:306-317 {!scroll.followingTail && ...} -- shows for EVERY released-tail state

== SA-7 residual: back-to-bottom click does not restore bottom-owned following ==
candidate main.rs:20266-20273 click: transcript_list.scroll_to_reveal_item(row_count-1); transcript_scrolled_up=false
gpui-0.2.2 list.rs:360-389 scroll_to_reveal_item always stores Some(offset), never restores None bottom sentinel
oracle use-chat-scroll.ts:193-197 returnToBottom restores followTail ownership

== binary verification ==
manifest candidate_commit: 71192adb8480ad4c6102f808a241edc620829e61 built_at 2026-11-29T13:05:31Z
dsh sha256 961d514e... == manifest MATCH; dsh-gpui 965e8525... == manifest MATCH

== runtime lock ==
lane=memory-base-light
pid=77480
acquired=2026-11-29T13:07:23Z acquired by another lane (memory-base-light pid 77480 at 13:07:23Z)
runtime status: not launched -- static exact-candidate evidence decisive for all six defect classifications
