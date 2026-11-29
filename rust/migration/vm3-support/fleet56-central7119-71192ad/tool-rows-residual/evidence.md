# fleet56 tool-rows-residual validation evidence

## Scope and verdict

- Lane: `tool-rows-residual` — tool/activity rows collapse/expand, nested rows, timing, icons, errors, process rows, and ask-question row/bubble behavior versus the TypeScript/React oracle.
- Exact candidate validated: `71192adb8480ad4c6102f808a241edc620829e61` (direct central `gpui-rust-rewrite` snapshot; subject `71192adb8480ad4c6102f808a241edc620829e61 2026-11-29T04:54:52-08:00 Align standalone system prompt and Plugins action presentation`).
- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; oracle dirty: `false`.
- Verdict: **fail**. `14` oracle-parity defects remain. No fleet55 defect revalidated as fixed. The post-fleet55 Ask question-reply copy-feedback wiring is a positive new chrome sub-surface, and native Think row rendering improved, but neither closes any counted tool-row defect.
- Validation mode: evidence-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, extra worktrees, or deletion outside this artifact/temp scope.

## Why this is not copied from fleet55

The exact candidate was inspected with `git show 71192adb8480ad4c6102f808a241edc620829e61:<path>` by `validate_static.py`; no mutable parent-checkout Rust source was used. `static/static-checks.json` was regenerated at `2026-11-29T13:23:48.769993Z` from exact `71192adb` content. Oracle evidence was read from the clean oracle checkout and mechanically summarized in `static/oracle-feature-checks.json`.

A mechanical cross-candidate hash check (`static/lane-file-hash-comparison.json`) shows these lane files changed since fleet55 `973e20525b92dc7cd03d9f693c4dac30531dc9eb`:

```
rust/apps/dsh-gpui/src/main.rs, rust/crates/client/ui-chat/src/units/u115a/transcript.rs, rust/crates/client/ui-chat/src/units/u116b/reasoning.rs
```

The decisive files for the counted tool-row defects — `u127a/render.rs`, `u127a/cards.rs`, `u127a/assembly.rs`, `u127a/row.rs`, `u127a/ask.rs`, `u115a/view.rs`, `u116b/process_group.rs`, and `u126a/turn_process_view.rs` — are byte-identical to fleet55. The `main.rs`/`transcript.rs` delta is the QuestionReply copy-feedback interaction; `u116b/reasoning.rs` is the separate native Think row improvement. Exact grep/count evidence still shows zero production process-composition integration and the same u127a assembly/render mechanics. Every verdict below is independently based on exact `71192adb` predicates, not fleet55 inheritance.

## Exact-candidate mechanical checks

Key values from `static/static-checks.json` and `static/exact-feature-checks.json`:

| check | exact 71192adb value | meaning |
|---|---:|---|
| `production_render_chat_count` | `0` | production transcript does not call oracle-shaped `render_chat` |
| `production_render_chat_node_count` | `0` | production transcript does not call `render_chat_node` |
| `production_process_group_mentions` | `0` | production `main.rs` does not compose process groups |
| `production_chat_projection_mentions` | `0` | production `main.rs` does not use `ChatProjection` |
| `nested_children_flattened_recursive` | `True` | child calls are emitted recursively as sibling rows |
| `nested_geometry_only_padding` | `True` | nesting is represented by `depth * 16px` left padding |
| `exact_tool_parent_none_count` | `2` | exact reconstruction drops parent identity twice |
| `exact_tool_subcalls_empty_count` | `2` | exact reconstruction drops children twice |
| `generic_has_chevron_down_outline_in_tool_row` | `False` | no oracle collapsed-hover chevron preview |
| `generic_has_hover_in_tool_row` | `False` | no oracle hover transition in row chrome |
| `generic_header_colors_whole_row` | `True` | error/warning color hits the whole header |
| `tool_key_includes_seq` | `True` | expansion key includes mutable row sequence |
| `tool_seq_uses_result_or_call_time` | `True` | sequence changes when result arrives |
| `turn_error_disclosure_removed` | `True` | stopped/error turn rows remove disclosure rather than always-open disabled chrome |
| `turn_control_has_no_has_content_gate_in_production` | `True` | no oracle `hasContent` gate |
| `completed_process_groups_bash_only` | `True` | completed-turn grouping is only consecutive bash |
| `completed_process_ignores_step_grouping_settings` | `True` | oracle step grouping settings are not honored |
| `terminal_null_exit_flattened_to_success` | `True` | explicit `[exit code: null]` is flattened to success |
| `assembly_single_file_body_suppression_absent` | `True` | no single-file raw-args suppression |
| `assembly_auto_review_fallback_absent` | `True` | no Auto Review denial fallback/copy |
| `assembly_terminal_failure_promotion_absent` | `True` | nonzero/signal terminal result is not promoted to row error state |
| `tool_row_has_running_text_shimmer` | `False` | running row title/summary are static |
| `ask_result_model_used` | `True` | specialized ask model remains partially wired |
| `ask_inputs_default_only` | `True` | projection/inbox facts are always default false/None |
| `ask_action_not_copied` | `True` | reopen/review/disabled-review actions are dropped |
| `ask_panel_action_not_rendered` | `True` | native tool rows pass `panel: None` |
| `question_reply_copy_feedback_wired` | `True` | new positive bubble copy-feedback wiring |

Settings-mode keys remain persistence/synchronization only: `transcriptView` count `4`, `collapseTiming` count `3`, `foldedReplies` count `3`. Exact grep evidence is `static/production-integration-grep.txt`.

## Binary freshness and runtime serialization

- Manifest: `/Users/devin/dsh-fleet56-runtime/build-manifest.json`; candidate `71192adb8480ad4c6102f808a241edc620829e61`; build exit `0`; manifest built at `2026-11-29T13:05:31.842708+00:00`.
- Canonical runtime binary verified: `/Users/devin/dsh-fleet56-runtime/dsh-gpui`; sha256 `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461`; size `60595824`; sha/size/mtime match manifest: `True`/`True`/`True`; mtime `2026-11-29T13:05:31.715468Z`.
- Target binary sha/size also matched (`True`/`True`), with target mtime `2026-11-29T13:03:45.230437Z` recorded transparently in `logs/binary-verification.json`.
- Binary verification time: `2026-11-29T13:23:49.275615Z`. Runtime-attempt binary verification: `2026-11-29T13:20:20.884100Z`.
- Runtime status: `blocked-lock-contention-no-launch-static-verdict-conclusive`. Lock waits observed before abort/no-acquisition: `37` (owners are in `logs/runtime-actions.jsonl`; no lock was stolen).
- Lock acquired: `not reached`; owner `not reached`.
- Launch: `not reached`, pid `n/a`, binary `n/a`; binary built at `2026-11-29T13:05:31.842708+00:00`.
- Backend Ready observed: `not reached`; ready `n/a`.
- Process tree finished: `not reached`, exit `n/a`; lock released `not reached`.
- Screenshots:
  - No runtime screenshot captured.
- Runtime interpretation: screenshots/clicks are corroborative. Even a fully hydrated screenshot cannot overturn exact production-source facts such as zero `render_chat`/process-group integration, mutable expansion keys, discarded nested identity, absent hover preview, absent running shimmer, or assembly regressions.

## Defect matrix summary

Full reproduction steps, oracle references, exact candidate references, and machine-readable evidence links are in `pass-fail-matrix.json`.

| id | severity | fleet45/fleet55 classification | surface | exact-candidate finding |
|---|---:|---|---|---|
| TOOLROWS-002 | major | residual-unchanged-at-71192 | chat nested tool rows | Nested subcalls are still recursively emitted as sibling flat rows and indented only by depth*16px padding; the oracle nested bordered subCalls container remains absent. transcript.rs changed only for QuestionReply copy interaction since fleet55, not this shape. |
| TOOLROWS-003 | major | residual-unchanged-at-71192 | chat nested tool identity | exact_tool_block still hard-codes parent_call_id: None twice and sub_calls: Vec::new() twice, discarding nested parent/child identity whenever exact tool blocks are reconstructed. |
| TOOLROWS-004 | major | residual-unchanged-at-71192 | generic tool row disclosure affordance | Collapsed expandable rows still always use the business glyph and have no hover down-chevron preview or hover color transition. Exact-candidate tool_row contains no chevron-down-outline, hover, on_hover, or group_hover in its row chrome. |
| TOOLROWS-005 | major | residual-unchanged-at-71192 | tool row error/stopped state color | row_color red/warning is still applied to the entire header and inherited by the leading glyph/title. Oracle keeps row chrome in the normal inherited color and colors only the collapsed summary segment. |
| TOOLROWS-008 | major | residual-unchanged-at-71192 | tool row expansion persistence | Expansion keys still include mutable row seq (tool:{seq}:{call_id}); seq switches from call.time to result_seq when the result arrives, losing manual expansion state. |
| TOOLROWS-009 | major | residual-unchanged-at-71192 | whole-turn process disclosure | Production still lacks the oracle foldable+hasContent+alwaysOpen gate. Every completed turn row receives disclosure interaction without a content check, while stopped/error rows remove the control instead of retaining disabled always-open chrome. The corrected u126a/u115a implementation exists but is not used by production main.rs. |
| TOOLROWS-010 | critical | residual-unchanged-at-71192 | process/activity group rows integration | Production GPUI transcript still bypasses oracle process-group/activity-row composition: exact main.rs has zero render_chat, render_chat_node, process_group, and ChatProjection references. The candidate still has only a bash-only completed-turn regrouping hack inside completed_process_rows and leaves transcriptView/collapseTiming/foldedReplies as settings-surface state; the fuller u115a/u116b process composition remains unwired. |
| TOOLROWS-011 | major | residual-unchanged-at-71192 | inner tool disclosure reset on turn fold | Turn toggling still only inserts/removes the turn key in process_open_rows and never advances a reset generation or removes inner row keys; manually expanded inner rows remain expanded after collapse/reopen. |
| TOOLROWS-012 | major | residual-unchanged-at-71192 | terminal rows explicit null exit | terminal_failed still calls exit_code.flatten(), discarding the explicit-null state. An output ending in [exit code: null] is treated as success instead of oracle failure/noExitCode capsule. |
| TOOLROWS-013 | major | new-post-fleet45-regression-residual-unchanged-at-71192 | single-file tool expansion body | assemble_tool_row still passes base.body_raw unconditionally and contains no single_file suppression. Single-file read/write/edit rows can expose the raw JSON args body on generic/fallback expansion even though the oracle suppresses it because the path link/card is the only args interaction. |
| TOOLROWS-014 | critical | new-post-fleet45-regression-residual-unchanged-at-71192 | Auto Review denied tool rows | Assembly still does not detect/localize auto_review_denial, does not suppress specialized cards or raw input, and does not replace output/error summary with the oracle denial copy. The data is still derived in row.rs but dropped by assembly. |
| TOOLROWS-015 | major | new-post-fleet45-regression-residual-unchanged-at-71192 | terminal-backed row failure state | Assembly never promotes an otherwise successful terminal result with nonzero exit/signal to ToolRowState::Error. Non-ask terminal rows still fall back to base.state; the terminal card/badge logic recognizes nonzero/signal without fixing oracle row state/status. |
| TOOLROWS-016 | major | new-post-fleet45-regression-changed-not-fixed-partial-residual-at-71192 | ask_user_question tool rows | The fleet55 partial improvement remains but the regression is still not fixed. assembly invokes ask_question_row_model for running or result ask_user_question rows, copies summary/state/transcript, and transcript.rs emits separate native QuestionReply bubbles for answered calls. However assembly still passes AskQuestionInputs::default(), never wires revealPanel/reviewPanel or userQuestions/inbox projection facts, drops the model action selection, and native transcript rendering still sets panel: None. It therefore cannot represent answerable pending rows, late-settled rows, queued replies, reopen/review actions, or the timed-question portion of the oracle state machine. New 71192 copy feedback affects the separate reply bubble only and does not close this tool-row defect. |
| TOOLROWS-017 | minor | new-post-fleet45-regression-residual-unchanged-at-71192 | running tool-row shimmer/timing animation | Exact 71192 tool_row computes/passes running state but renders title and summary as plain SharedString values; no text_shimmer use exists in u127a render. Oracle DisclosureRow wraps title/collapsed content in TextShimmer active={running}, producing the running activity highlight. |

## Passes / fixed-or-unchanged surfaces

- **trajectory/activity ledger integration** — `pass-remains-pass`: Production wiring remains present: dsh-client-ui-trajectory dependency, NativeSessionView::Trajectory, and trajectory_table clone are still in exact main/Cargo sources.
- **tool variant icons** — `pass-remains-pass`: u127a icon_name still maps search/read/bash/write/edit/code/others to the oracle-shaped glyph names; render.rs is byte-identical to fleet55.
- **whole-turn elapsed duration basics** — `pass-remains-pass`: completed turn rows still use a minimum one-second duration and suppress duration for stopped/error turns; this does not mitigate TOOLROWS-009.
- **terminal failure predicate inside expanded card for nonzero/signal** — `pass-remains-pass-partial`: Nonzero/signal settled executions still affect terminal card failure coloring and exit labels; explicit null remains TOOLROWS-012 and whole-row state promotion remains TOOLROWS-015.
- **answered ask_user_question separate native reply bubble** — `pass-remains-pass`: Projection and rendering remain present. New at 71192, the bubble copy interaction now carries per-reply copied feedback instead of the old plain copy closure.
- **question-reply copy feedback** — `fixed-post-fleet55-subsurface`: 71192 adds copied_question_replies state, a one-second per-reply reset task, QuestionReplyInteraction plumbing, copied/check icon switching, and an exact GPUI test. This is a positive post-fleet55 change but only a bubble chrome sub-surface; it does not close TOOLROWS-016.
- **native Think row disclosure/body rendering** — `changed-post-fleet55-not-a-tool-row-defect-closure`: u116b/reasoning.rs changed after fleet55 to add hover chevron affordance and compact markdown body parity. That improvement belongs to the thinking-row surface and does not alter the unwired process grouping or tool-row defects counted here.
- **ask_user_question running, cancelled/interrupted, and in-time answered row text/cards** — `changed-improved-but-insufficient-remains`: The fleet55 specialized-model improvement remains: running rows use ask.waiting and result rows can use ask.answered/transcript cards. It remains insufficient because timed projection inputs and panel actions are absent (TOOLROWS-016).

## Oracle comparison anchor points

Important oracle references are excerpted in:

- `static/oracle-tool-call-tree.txt` — nested `subCalls` bordered container and child identity.
- `static/oracle-disclosure-row.txt` and `static/oracle-running-shimmer.txt` — hover chevron/color and `TextShimmer`.
- `static/oracle-tool-row.txt` — row color composition, disclosure wiring, collapsed summary.
- `static/oracle-turn-process.txt` — foldable/hasContent/alwaysOpen and reset semantics.
- `static/oracle-process-groups.txt` — process-group/activity composition.
- `static/oracle-terminal.txt` — explicit-null/nonzero/signal failure semantics.
- `static/oracle-generic-tool-card.txt` — single-file suppression, Auto Review fallback, terminal failure promotion.
- `static/oracle-ask-question-row.txt` and `static/oracle-question-reply.txt` — full ask row projection/panel state machine and reply bubble nodes.
- `static/oracle-feature-checks.json` — machine-readable oracle predicates; naive string tests were corrected with exact basis strings where React imports/CSS names differ.

## Artifact inventory

- `result.json` — lane machine-readable final result.
- `pass-fail-matrix.json` — machine-readable defect/pass matrix with reproduction steps and exact oracle/candidate file-line references.
- `static/static-checks.json`, `static/exact-feature-checks.json`, `static/oracle-feature-checks.json` — exact-commit mechanical predicates.
- `static/*.txt` — line-numbered exact candidate and oracle excerpts.
- `static/lane-file-hash-comparison.json`, `static/fleet55-to-candidate-*.diff` — fleet55-to-candidate lane delta evidence.
- `logs/binary-verification.json`, `logs/runtime-summary.json`, `logs/runtime-actions.jsonl`, `logs/dsh-gpui.stderr.log` — freshness/serialization evidence where runtime completed.
- `build-manifest-copy.json` — small manifest copy.
- `commands.txt` — principal exact commands.
- `validate_static.py`, `build_matrix.py`, `write_report.py`, `scripts/` — small reproducibility scripts only.

## Bottom line

Exact central 71192adb still fails tool/activity-row oracle parity: all 14 fleet55 defects remain residual; production still bypasses oracle process composition and tool rows keep the same nested/disclosure/expansion/error/terminal/ask/shimmer defects. Post-fleet55 forward motion is narrow positive chrome: Ask question-reply copy feedback is now wired and Think row disclosure/body rendering improved outside the counted tool-row defect set.
