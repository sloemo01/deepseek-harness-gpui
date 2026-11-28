# UI conversation matrix

Lane: `ui-conversation-matrix`  
Purpose: support-only source map and parity inventory for the native Rust/GPUI rewrite. This directory intentionally contains no production implementation code.

## Artifacts

- `conversation_matrix.json` — canonical machine-readable inventory: 43 rows, 12 categories, 126 oracle citations, 70 native citations.
- `conversation_matrix.csv` — compact row/status index generated from the JSON.
- `build_matrix.py` — deterministic generator for the JSON and CSV.
- `validate_matrix.py` — read-only citation/schema validator.

Regenerate and validate:

```sh
python3 build_matrix.py
python3 validate_matrix.py
```

`validate_matrix.py` checks oracle citations against `/Users/devin/repos/deepseek-harness` and native citations using read-only `git show` in `/Users/devin/repos/deepseek-harness-gpui`. It performs no git mutation.

## Inspected surfaces

Oracle checkout:

- `/Users/devin/repos/deepseek-harness`

Native refs inspected read-only:

- `origin/devin/lane-ui-conversation-tools` — partial conversation/chat/approval/feedback/user-question/renderer lane work.
- `origin/gpui-rust-rewrite` — current GPUI shell evidence.
- `origin/devin/lane-plugin-apps-shell` was compared during evidence gathering; its inspected `rust/apps/dsh-gpui/src/main.rs` matched the shell evidence used here.

No implementation `src/units` production directory, manifest, ownership file, oracle source, or git state was edited.

## Fact versus assessment convention

Cited source paths, refs, symbols, and line ranges are verified facts. The `parity`, `native_state`, `integration_state`, and `gaps` fields are direct-source-comparison assessments. Absence wording means “not present in the inspected refs/files”; it is not a claim about uninspected private branches.

## Coverage categories

The matrix covers:

1. Screen/shell composition: main panel, session header, view tabs, active views, blank hero, resident composer/scrollport, session side panel.
2. Composer behavior: editor surface, keymap, submit machine, queue/steer policy, primary action, toolbar slots, attachments/uploads, draft persistence, queue dock, context meter.
3. Transcript/projection and streaming: event assembler, live text/reasoning/tool-call accumulation, running-turn state.
4. Transcript rendering/interactions: row rendering, markdown, reasoning, images, user/steering bubbles, actions, retry/error notices, commands/compaction/history, scroll/navigation, text selection.
5. Tool rendering: lifecycle/nesting, process grouping, visual card tree and built-in toolviews.
6. Approvals: composer takeover and card/keyboard behavior.
7. Message feedback: entry points and versioned controller.
8. User questions: entry points, question flow, wait/review state, reply projection.
9. Composition machinery: slot registry and localization.

## Headline findings

Distribution across 43 rows: `high` 3, `medium` 10, `low` 17, `none` 13.

1. **Native conversation projection is meaningful but partial.** `rust/crates/client/ui-conversation/src/units/u117a/assembler.rs` implements sequence gating, typed node folding, live text/reasoning/tool-call deltas, tool nesting, retries, errors, commands and compaction. It lacks much of the oracle assembler’s location index, group/view machinery, paging/window behavior, inherited history, turn-tail/system-prompt/turn-trigger handling, visibility trimming and publication scheduling.
2. **Native process summarization is one of the strongest ports.** `rust/crates/client/ui-chat/src/units/u115a/process.rs` contains category mapping, detail extraction, nested/context summaries and localized titles. The GPUI transcript renders this only as simple rows in `rust/crates/client/ui-chat/src/units/u115a/transcript.rs`.
3. **The transcript is low-fidelity.** `transcript.rs` projects user/assistant/reasoning/process/notice/error rows and renders plain GPUI text/divs. Markdown, images, rich tool cards, local echoes, node actions, selection interactions, command/compaction/history cards and turn navigation are absent or model-only.
4. **The composer is still a shell mock.** `rust/apps/dsh-gpui/src/main.rs` stores one local `draft` string and `send` appends only a local user `Message`; `composer_key` manually handles Enter, Shift+Enter, Backspace and character insertion. There is no Lexical-equivalent editor, Host submit machine, queue/steer policy, attachments/uploads, draft persistence, toolbar model/permission/plan controls, queue dock or context meter.
5. **The shell is not wired to the lane conversation assembler.** Evidence is split across refs: the shell implementation is on `origin/gpui-rust-rewrite`, while the substantive conversation lane files are on `origin/devin/lane-ui-conversation-tools`; no inspected ref demonstrates the shell routing session events through `ConversationAssembler`.
6. **Approval card is a close partial port but not integrated.** `rust/crates/client/ui-approval/src/units/u124a/card.rs` implements a GPUI card, actions and Enter/Escape answer state. The oracle waterfall listener, pending interaction registry, composer selector/takeover, localization/display-reason resolution and structured warning behavior are not wired.
7. **Feedback is controller-only in native.** `rust/crates/client/ui-message-feedback/src/units/u125c/controller.rs` ports portions of versioned rate/retract/conflict behavior, but no like/dislike actions, dialog, `/feedback` command, overlay, feedback service or transcript integration was found.
8. **User questions are state/data-only in native.** `rust/crates/client/ui-user-questions/src/units/u123a/draft.rs` and `reply.rs` implement drafts/navigation/reply projection, but no composer takeover UI, card mirroring, countdown/focus/review controls, or answered-question transcript rendering was found.
9. **Visual tool UI is the largest transcript gap.** Oracle `packages/client/ui-tool/src/client/apply.ts` registers `ToolCallTree` plus built-in toolviews; native `rust/crates/client/ui-tool/src/units/u127a/mod.rs` through `u127d/mod.rs` remained placeholders in the inspected lane. Some web/LSP presentation metadata exists, but it is not a GPUI visual card implementation.
10. **Native slot machinery is much narrower than the oracle.** `rust/crates/client/ui-renderer/src/units/u124a/registry.rs` ports ownership/root/child authorization basics, but not the oracle’s keyed/list/chain/factory/scoped-store/subscription/error-supervision/React-binding feature set.

## Important caution

`main` in the rewrite checkout is not a sufficient parity oracle by itself: several conversation/chat units there are placeholders. This matrix therefore uses the active lane branch for native implementation evidence and the shell branch for shell evidence. Treat cross-branch “integrated” behavior as unproven unless both sides are present in one ref or a future integration branch.
