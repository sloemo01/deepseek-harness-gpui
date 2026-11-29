# fleet55 tool-rows-residual validation evidence

## Scope and verdict

- Lane: `tool-rows-residual` — tool/activity rows collapse/expand, nested rows, timing, icons, errors, process rows, and ask-question row/bubble behavior versus the TypeScript/React oracle.
- Exact candidate validated: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (direct central `gpui-rust-rewrite` snapshot; subject `Render answered Ask questions in a separate native reply bubble`).
- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; oracle dirty: `false`.
- Verdict: **fail**. `14` oracle-parity defects remain. No fleet54 defect revalidated as fully fixed. `TOOLROWS-016` is materially changed and partially improved, but remains a defect. One Ask reply-bubble sub-surface is a new pass, not a defect closure.
- Validation mode: evidence-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, extra worktrees, or deletion outside this artifact/temp scope.

## Why this is not copied from fleet54

The exact candidate was inspected with `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:<path>` by `validate_static.py`; no mutable parent-checkout Rust source was used. `static/static-checks.json` was regenerated at `2026-11-29T12:16:56.689461Z` from exact `973e2052` content.

A mechanical cross-candidate hash check (`static/lane-file-hash-comparison.json`) shows these lane files changed since fleet54 `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`:

- `rust/apps/dsh-gpui/Cargo.toml`
- `rust/apps/dsh-gpui/src/main.rs`
- `rust/crates/client/ui-chat/Cargo.toml`
- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs`
- `rust/crates/client/ui-tool/src/units/u127a/assembly.rs`

The core row files `u127a/render.rs`, `u127a/cards.rs`, `u127a/row.rs`, `u115a/view.rs`, `u116b/process_group.rs`, and `u126a/turn_process_view.rs` are byte-identical to fleet54. That mechanically preserves the disclosure affordance/color, terminal-null, Auto Review, terminal-state, shimmer, nested exact-block, and unused-process-composition facts. The transcript/assembly diffs are the Ask answered-card/reply-bubble work. `main.rs` changed substantially for unrelated product surfaces, but exact grep/count evidence still shows zero production process-composition integration. Every verdict below is independently based on exact `973e2052` predicates, not fleet54 inheritance.

## Exact-candidate mechanical checks

Key values from `static/static-checks.json` and `static/exact-feature-checks.json`:

| check | exact 973e2052 value | meaning |
|---|---:|---|
| `production_render_chat_count` | `0` | production transcript does not call oracle-shaped `render_chat` |
| `production_render_chat_node_count` | `0` | production transcript does not call `render_chat_node` |
| `production_process_group_mentions` | `0` | production `main.rs` does not compose process groups |
| `production_chat_projection_mentions` | `0` | production `main.rs` does not use `ChatProjection` |
| `nested_children_flattened_recursive` | `true` | child calls are emitted recursively as sibling rows |
| `nested_geometry_only_padding` | `true` | nesting is represented by `depth * 16px` left padding |
| `exact_tool_parent_none_count` | `2` | exact reconstruction drops parent identity twice |
| `exact_tool_subcalls_empty_count` | `2` | exact reconstruction drops children twice |
| `generic_has_chevron_down_outline_in_tool_row` | `false` | no oracle collapsed-hover chevron preview |
| `generic_has_hover_in_tool_row` | `false` | no oracle hover transition in row chrome |
| `generic_header_colors_whole_row` | `true` | error/warning color hits the whole header |
| `tool_key_includes_seq` | `true` | expansion key includes mutable row sequence |
| `tool_seq_uses_result_or_call_time` | `true` | sequence changes when result arrives |
| `turn_error_disclosure_removed` | `true` | stopped/error turn rows remove disclosure rather than always-open disabled chrome |
| `turn_control_has_no_has_content_gate_in_production` | `true` | no oracle `hasContent` gate |
| `completed_process_groups_bash_only` | `true` | completed-turn grouping is only consecutive bash |
| `completed_process_ignores_step_grouping_settings` | `true` | oracle step grouping settings are not honored |
| `terminal_null_exit_flattened_to_success` | `true` | explicit `[exit code: null]` is flattened to success |
| `assembly_single_file_body_suppression_absent` | `true` | no single-file raw-args suppression |
| `assembly_auto_review_fallback_absent` | `true` | no Auto Review denial fallback/copy |
| `assembly_terminal_failure_promotion_absent` | `true` | nonzero/signal terminal result is not promoted to row error state |
| `tool_row_has_running_text_shimmer` | `false` | running row title/summary are static |
| `ask_result_model_used` | `true` | new at 973e2052: result ask rows invoke the specialized pure model |
| `ask_transcript_copied_to_render_model` | `true` | new at 973e2052: answered/unanswered transcript card can render |
| `ask_inputs_default_only` | `true` | residual: projection/inbox facts are always default false/None |
| `ask_action_not_copied` | `true` | residual: reopen/review/disabled-review actions are dropped |
| `ask_panel_action_not_rendered` | `true` | residual: native tool rows pass `panel: None` |
| `question_reply_from_tool_result_present` | `true` | new pass: in-time answered result projects a separate reply row |
| `question_reply_context_surface_present` | `true` | new pass: user-question-reply context projects a separate reply row |
| `question_reply_bubble_render_present` | `true` | new pass: native `question_reply_bubble` is wired |

Settings-mode keys remain persistence/synchronization only: `transcriptView` count `4`, `collapseTiming` count `3`, `foldedReplies` count `3`. Exact grep evidence is `static/production-integration-grep.txt`.

## Binary freshness and runtime serialization

- Manifest: `/Users/devin/dsh-fleet55-runtime/build-manifest.json`; candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`; build exit `0`; manifest built at `2026-11-29T12:16:25.255056+00:00`.
- Canonical runtime binary verified: `/Users/devin/dsh-fleet55-runtime/dsh-gpui`; sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`; size `60422256`; sha/size match manifest: `true`/`true`; mtime `2026-11-29T12:16:25.150272Z` exactly matches the manifest copy mtime.
- Target binary also matched sha/size (`/tmp/dshcentralrel-target/release/dsh-gpui`), with target mtime `2026-11-29T12:14:39.567226Z` recorded transparently in `logs/binary-verification.json`.
- Binary verification times: first static verification `2026-11-29T12:16:57.213518Z`; runtime pre-launch verification `2026-11-29T12:27:54.229323Z`.
- Runtime status: **fresh-binary launch completed; seeded-session click probe was activation/selection-inconclusive**. An initial bounded lock wait timed out under other owners; a retry acquired `/tmp/dsh55-runtime-lock` at `2026-11-29T12:28:14.846544Z` with owner `lane=tool-rows-residual`, pid `90252`.
- Launch: `2026-11-29T12:28:14.847085Z`, pid `96637`, binary `/Users/devin/dsh-fleet55-runtime/dsh-gpui`; backend Ready observed `2026-11-29T12:28:31.830495Z`.
- Window: id `2092`, bounds X=160 Y=190 Width=1280 Height=820.
- Screenshots: `2026-11-29T12:28:32.124796Z` `screenshots/00-launch.png` sha256 `8294eeef1011adc4a4162ad502fa37ef3a33f0c1c8ab71bee26dfbec424e0d24`; `2026-11-29T12:28:37.904819Z` `screenshots/02-first-session-row.png` sha256 `c50a209fe6ed1b480c9af0c9b4f7351d66fb7d33a88b1c765adddf0ffb790f89`; `2026-11-29T12:28:42.144051Z` `screenshots/02-second-session-row.png` sha256 `480f402012520b28c328c5675610f127a3f7720c3dd0b3c0848d1c4ecca694c7`.
- Interaction result: the seeded workspace and session row are visible, and the two post-click screenshots differ slightly, but the main surface remains the New Session/composer rather than hydrating the transcript; the menu bar still belongs to System Settings. Treat this as probe activation/selection inconclusive, not as a row-parity defect and not as evidence against exact-source defects.
- Process tree terminated: `2026-11-29T12:28:42.349707Z`, exit `-15`; lock released `2026-11-29T12:28:42.351548Z` after termination. The next lane owner appears only after release.
- Temp state `/tmp/dsh55-tool-rows-runtime` was removed by the runtime script. Artifacts contain no binaries, node_modules, payload caches, `.tmp` extraction trees, target directories, or large runtime state; screenshots/logs/JSON/small source excerpts only.
- Runtime impact on verdict: none. Even a fully hydrated screenshot could not overturn exact production-source facts such as zero `render_chat`/process-group integration, mutable expansion keys, discarded nested identity, absent hover preview, absent running shimmer, or the assembly regressions.

## Defect matrix summary

Full reproduction steps, oracle references, exact candidate references, and machine-readable evidence links are in `pass-fail-matrix.json`.

| id | severity | fleet45/fleet54 classification | surface | exact-candidate finding |
|---|---:|---|---|---|
| TOOLROWS-002 | major | residual | chat nested tool rows | Nested subcalls are still recursively emitted as sibling flat rows and indented only by depth*16px padding; the oracle nested bordered subCalls container remains absent. |
| TOOLROWS-003 | major | residual | chat nested tool identity | `exact_tool_block` still hard-codes `parent_call_id: None` twice and `sub_calls: Vec::new()` twice, discarding nested parent/child identity whenever exact tool blocks are reconstructed. |
| TOOLROWS-004 | major | residual | generic tool row disclosure affordance | Collapsed expandable rows still always use the business glyph and have no hover down-chevron preview or hover color transition. |
| TOOLROWS-005 | major | residual | tool row error/stopped state color | `row_color` red/warning is still applied to the entire header and inherited by the leading glyph/title; oracle colors only the collapsed summary segment. |
| TOOLROWS-008 | major | residual | tool row expansion persistence | Expansion keys still include mutable row seq (`tool:{seq}:{call_id}`); seq switches from call.time to result_seq when the result arrives, losing manual expansion state. |
| TOOLROWS-009 | major | residual/changed-not-fixed | whole-turn process disclosure | Production still lacks the oracle foldable+hasContent+alwaysOpen gate; corrected u126a/u115a code remains unused. |
| TOOLROWS-010 | critical | residual/changed-not-fixed | process/activity group rows integration | Production still has zero `render_chat`, `render_chat_node`, `process_group`, and `ChatProjection` references and only a bash-only completed-turn grouping hack. |
| TOOLROWS-011 | major | residual | inner tool disclosure reset on turn fold | Turn toggling still only inserts/removes the turn key and never resets hidden inner row disclosure state. |
| TOOLROWS-012 | major | residual | terminal rows explicit null exit | `terminal_failed` still flattens explicit null exit to absence/success instead of oracle failure/noExitCode. |
| TOOLROWS-013 | major | new-post-fleet45-regression-residual | single-file tool expansion body | `assemble_tool_row` still passes `base.body_raw` unconditionally and has no single-file suppression. |
| TOOLROWS-014 | critical | new-post-fleet45-regression-residual | Auto Review denied tool rows | Assembly still drops `auto_review_denial`, specialized-card/raw-input suppression, and oracle denial copy. |
| TOOLROWS-015 | major | new-post-fleet45-regression-residual | terminal-backed row failure state | Assembly still does not promote nonzero/signal terminal results to row error state. |
| TOOLROWS-016 | major | new-post-fleet45-regression-changed-not-fixed-partial | ask_user_question tool rows | Materially improved at 973e2052: running, cancelled/interrupted, and in-time answered rows can use specialized summary/state/transcript. Still residual because projection/inbox inputs are hard-coded default, action selection is dropped, panel callbacks are absent, and pending/late-settled/queued states cannot match oracle. |
| TOOLROWS-017 | minor | new-post-fleet45-regression-residual | running tool-row shimmer/timing animation | Running title/summary are plain static `SharedString`; no `text_shimmer` equivalent exists in u127a render. |

## Passes / fixed-or-unchanged surfaces

- **trajectory/activity ledger integration** — `pass-remains-pass`: production wiring remains present (`dsh-client-ui-trajectory`, `NativeSessionView::Trajectory`, `trajectory_table.clone()`). Evidence: `static/static-checks.json`.
- **tool variant icons** — `pass-remains-pass`: u127a `icon_name` still maps search/read/bash/write/edit/code/others to the oracle-shaped glyph names. Evidence: `static/rust-tool-icons.txt`, `static/oracle-tool-icons.txt`.
- **whole-turn elapsed duration basics** — `pass-remains-pass`: minimum one-second duration and suppression for stopped/error turns remain; this does not mitigate TOOLROWS-009. Evidence: `static/rust-main-key-sections.txt`, `static/oracle-turn-process.txt`.
- **terminal failure predicate inside expanded card for nonzero/signal** — `pass-remains-pass-partial`: nonzero/signal still affects terminal card failure coloring and exit labels; explicit null remains TOOLROWS-012 and row-state promotion remains TOOLROWS-015. Evidence: `static/rust-u127a-terminal-exact.txt`, `static/oracle-terminal.txt`.
- **answered ask_user_question separate native reply bubble** — `fixed-projection-subsurface-new-pass`: new exact code emits `Row::QuestionReply` for in-time answered tool results (`transcript.rs:502-531`) and user-question-reply context rows (`transcript.rs:632-649`), renders `question_reply_bubble` (`transcript.rs:1892-1905`), and has exact unit coverage (`transcript.rs:2265-2299`). Oracle references: `packages/client/ui-user-questions/src/client/question-reply.ts:168-241,247-286` and `QuestionReplyView.tsx:18-44`. This validates the projection/presence sub-surface only, not full copy/tooltip chrome parity, and does not close TOOLROWS-016.
- **ask_user_question running, cancelled/interrupted, and in-time answered row text/cards** — `changed-improved-but-insufficient`: `assembly.rs:72-110` now calls `ask_question_row_model` for running/result rows and copies summary/state/transcript. It still uses `AskQuestionInputs::default()`, drops the action selection, and passes `panel: None`, so TOOLROWS-016 remains.

## Oracle comparison anchor points

The oracle checkout is unchanged since fleet54 (`4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, clean). Important oracle references are excerpted in:

- `static/oracle-tool-call-tree.txt` — nested `subCalls` bordered container and child identity.
- `static/oracle-disclosure-row.txt` and `static/oracle-running-shimmer.txt` — hover chevron/color and `TextShimmer`.
- `static/oracle-tool-row.txt` — row color composition, disclosure wiring, collapsed summary.
- `static/oracle-turn-process.txt` — foldable/hasContent/alwaysOpen and reset semantics.
- `static/oracle-process-groups.txt` — process-group/activity composition.
- `static/oracle-terminal.txt` — explicit-null/nonzero/signal failure semantics.
- `static/oracle-generic-tool-card.txt` — single-file suppression, Auto Review fallback, terminal failure promotion.
- `static/oracle-ask-question-row.txt` and `static/oracle-question-reply.txt` — full ask row projection/panel state machine and reply bubble nodes.

## Artifact inventory

- `result.json` — lane machine-readable final result.
- `pass-fail-matrix.json` — machine-readable defect/pass matrix with reproduction steps and exact oracle/candidate file-line references.
- `static/static-checks.json`, `static/exact-feature-checks.json` — exact-commit mechanical predicates.
- `static/*.txt` — line-numbered exact candidate and oracle excerpts.
- `static/lane-file-hash-comparison.json`, `static/fleet54-to-candidate-*.diff` — fleet54-to-candidate lane delta evidence.
- `logs/binary-verification.json`, `logs/runtime-summary.json`, `logs/runtime-final.json`, `logs/runtime-actions.jsonl`, `logs/runtime-driver.stderr.log`, `logs/dsh-gpui.stderr.log` — freshness/serialization evidence.
- `build-manifest-copy.json` — small manifest copy.
- `commands.txt` — principal exact commands.
- `validate_static.py`, `build_matrix.py`, `scripts/` — small reproducibility scripts only.

## Bottom line

Exact central `973e2052` still fails tool/activity-row oracle parity. The critical production bypass (`TOOLROWS-010`) remains: production uses flat browser rows plus a bash-only grouping hack and never invokes oracle-shaped process composition. Fleet45 nested/disclosure/expansion/error-color/terminal-null defects remain residual. The post-fleet45 assembly/render simplification still regresses single-file raw-input suppression, Auto Review denial presentation, terminal row error promotion, ask-user-question row state/actions, and running shimmer. The meaningful forward motion is real but narrow: in-time answered Ask calls now project a separate native reply bubble and answered card content, matching one oracle projection sub-surface while leaving the full ask-row state machine unimplemented.
