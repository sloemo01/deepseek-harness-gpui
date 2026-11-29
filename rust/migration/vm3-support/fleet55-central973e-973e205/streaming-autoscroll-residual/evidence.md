# streaming-autoscroll-residual evidence — candidate 973e2052
Lane: `streaming-autoscroll-residual`  
Validation commit: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
Immediate fleet54 baseline: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
fleet45 comparison candidate: `94dca89161d346718661593dcac0d0b06be36273`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: `2026-11-29T12:21:44.364897Z`
Rust source was inspected only through `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:...` and exact baseline objects; the mutable parent checkout was not switched or edited.
## Binary/runtime freshness
Manifest `/Users/devin/dsh-fleet55-runtime/build-manifest.json` exactly names the candidate and both binary SHA-256/size pairs matched at verification time; see `binary-verification.txt` and `build-manifest.snapshot.json`. Manifest build completion: `2026-11-29T12:16:25.255056+00:00`. Verification time: `2026-11-29T12:21:44.364897Z`. No runtime process was launched: `/tmp/dsh55-runtime-lock` was present and owned by another lane (`lane=memory-base-light; pid=48601; acquired=2026-11-29T12:20:13Z`), and the static mismatches below are decisive without runtime. Launch time and screenshot time are therefore none; no runtime pass/fail claim is made and no screenshot exists.
## Oracle contract
1. `use-chat-scroll.ts:87-108`: own input follows tail; other tip changes follow only while `reading.followingTail` remains true.
2. `use-chat-reading.ts:7,277` plus `use-scroll-follow.ts:63-67`: bottom ownership accepts floor distance within a 25 px threshold (`FOLLOW_THRESHOLD + 1`).
3. `use-chat-reading.ts:159-190,243-258`: exact floor arrival repins; sampled reader movement publishes follow state rather than inferring it only from row visibility.
4. `use-chat-scroll.ts:193-197` and `ChatView.tsx:306-317`: Back-to-bottom is visible for every `!followingTail` and invokes `returnToBottom`, which cancels navigation and calls `reading.followTail()`.
5. `AssistantMarkdown.tsx:86-90,106-107,149`, `ReasoningRow.tsx:64-72`, and `ui-primitives/src/markdown/MarkdownText.tsx:63-90,189-217`: streaming reaches text and tail reasoning rows, uses running summary/shimmer chrome, root streaming state, and persistent incremental `StreamingRenderer` state.
6. `apps/web/tests/chat-scroll-contract.e2e.ts:1702-1726,1958-1989`: continued streaming/tool rows preserve the released reader anchor; clicking Back-to-bottom or reaching the floor repins subsequent growth.
## fleet45/fleet54 overlap matrix
| defect | verdict at 973e2052 | exact evidence |
|---|---|---|
| SA-1 streaming reasoning running state is dropped | **residual** | rust/crates/client/ui-chat/src/units/u115a/transcript.rs:100-104; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:591-597; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1708; rust/crates/client/ui-chat/src/units/u116b/reasoning.rs:108-124 |
| SA-2 assistant streaming state is ignored in production rendering | **residual** | rust/crates/client/ui-chat/src/units/u115a/transcript.rs:95-98; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:585-589; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2010-2019; rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:393-411; rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:1221-1265 |
| SA-3 row-count reset destroys released reader anchor and re-pins bottom | **residual** | rust/apps/dsh-gpui/src/main.rs:19928-19931; rust/apps/dsh-gpui/src/main.rs:6227; gpui-0.2.2/src/elements/list.rs:241-255,539-550 |
| SA-5 pin release lacks oracle 25 px tolerance | **residual** | gpui-0.2.2/src/elements/list.rs:502-520; rust/apps/dsh-gpui/src/main.rs:19954-19963 |
| SA-6 Back-to-bottom visibility underreports release | **residual** | rust/apps/dsh-gpui/src/main.rs:19954-19963; rust/apps/dsh-gpui/src/main.rs:20203-20232 |
| SA-7 Back-to-bottom click does not restore bottom-owned following | **residual** | rust/apps/dsh-gpui/src/main.rs:20218-20226; gpui-0.2.2/src/elements/list.rs:359-389 |
| SA-4 no Back-to-bottom affordance | **fixed in presence only; behavior remains defective through SA-6/SA-7** | `main.rs:20203-20232` |

`fleet54-to-candidate-relevant-compare.json` mechanically compares decisive snippets at the immediate fleet54 candidate and 973e2052. All seven decisive operation snippets are byte-identical after extraction, even though `transcript.rs` and `main.rs` changed elsewhere. `fleet45-relevant-snippet-compare.json` performs the same operation comparison against the fleet45 origin. `fleet54-diff-relevance.txt` records the lane-file diffstat and why the visible changes do not repair this lane; notably the post-fleet54 answered-question reply bubble adds another row-insertion path, making SA-3 no less relevant. `oracle-mechanical-comparison.json` records direct oracle mismatches. `static-checks.log` records exact negative-space greps: `StreamingMarkdownRenderer` has no production consumer, richer chat scroll architecture is absent from `main.rs`, and `main.rs` still uses local `transcript_scrolled_up` plus direct gpui list operations.

## Current defects and reproduction

### SA-1 — streaming reasoning running state is dropped (residual)

Start a turn whose assistant emits reasoning while row.status is running. The browser projection creates Row::Reasoning without status; the production adapter hard-codes running=false; the summary uses settled first-line chrome instead of the running latest-completed-paragraph/shimmer behavior.

Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:100-104`, `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:591-597`, `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1708`, `rust/crates/client/ui-chat/src/units/u116b/reasoning.rs:108-124`. Oracle refs: `packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx:106-107`, `packages/client/ui-chat/src/client/chat/ReasoningRow.tsx:64-72`.

### SA-2 — assistant streaming state is ignored in production rendering (residual)

Stream Markdown text. Row::Assistant carries streaming=true, but render_row_impl discards it and reparses the complete source through markdown_document; no production consumer uses StreamingMarkdownRenderer, so incremental frozen-block cache and streaming chrome differ from oracle.

Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:95-98`, `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:585-589`, `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2010-2019`, `rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:393-411`, `rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:1221-1265`. Oracle refs: `packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx:86-90,149`, `packages/client/ui-primitives/src/markdown/MarkdownText.tsx:63-90,189-217`.

### SA-3 — row-count reset destroys released reader anchor and re-pins bottom (residual)

Scroll up during streaming, then wait for a reasoning-to-text transition, tool/result row, answered-question reply bubble, workflow row, or running-status row. The shell calls ListState::reset; gpui clears logical_scroll_top to None, which bottom-aligned lists interpret as bottom pinned.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:19928-19931`, `rust/apps/dsh-gpui/src/main.rs:6227`, `gpui-0.2.2/src/elements/list.rs:241-255,539-550`. Oracle refs: `packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:100-108`, `apps/web/tests/chat-scroll-contract.e2e.ts:1702-1726`.

### SA-5 — pin release lacks oracle 25 px tolerance (residual)

From exact bottom, scroll upward by less than or equal to the oracle tolerance (25 px including the +1 conversion) but not exactly zero. Oracle remains followingTail; gpui writes Some(ListOffset) because new_scroll_top != scroll_max, permanently releasing bottom ownership.

Candidate refs: `gpui-0.2.2/src/elements/list.rs:502-520`, `rust/apps/dsh-gpui/src/main.rs:19954-19963`. Oracle refs: `packages/client/ui-chat/src/client/chat/use-chat-reading.ts:7,277`, `packages/client/ui-chat/src/client/chat/use-scroll-follow.ts:63-67`.

### SA-6 — Back-to-bottom visibility underreports release (residual)

Scroll beyond the oracle release threshold while the final row remains partly visible. Tail ownership is released in gpui, but visible_range.end still equals count, so transcript_scrolled_up stays false and no affordance appears; oracle shows it for every !followingTail.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:19954-19963`, `rust/apps/dsh-gpui/src/main.rs:20203-20232`. Oracle refs: `packages/client/ui-chat/src/client/chat/ChatView.tsx:306-317`.

### SA-7 — Back-to-bottom click does not restore bottom-owned following (residual)

Click the affordance during streaming, then allow the same row to grow. The click calls scroll_to_reveal_item, which always stores Some(offset), then hides the button; it never restores gpui’s bottom-pin sentinel None, so continued growth can strand the reader again.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:20218-20226`, `gpui-0.2.2/src/elements/list.rs:359-389`. Oracle refs: `packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:193-197`, `packages/client/ui-chat/src/client/chat/use-chat-reading.ts:83-88`, `apps/web/tests/chat-scroll-contract.e2e.ts:1958-1989`.

## Artifact discipline

No product source was edited; no branch was switched; no commit/PR/push occurred. No binaries, node_modules, target directories, payload caches, or runtime state trees were copied here. This directory contains logs/JSON/small source excerpts only; there are no screenshots because runtime was not launched. No temporary runtime state was created by this lane.
