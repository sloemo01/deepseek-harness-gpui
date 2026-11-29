# fleet54 tool-rows-residual validation evidence

## Scope and verdict

- Lane: `tool-rows-residual` — tool/activity rows collapse/expand, nested rows, timing, icons, errors, and process rows versus the TypeScript/React oracle.
- Exact candidate validated: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` (direct central `gpui-rust-rewrite` snapshot).
- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; oracle dirty: `False`.
- Verdict: **fail**. `14` oracle-parity defects are present. No fleet45/fleet53 defect revalidated as fixed. Thirteen retain the fleet53 defect shape; `TOOLROWS-016` changed materially but only partially improved running `ask_user_question` summary text and remains a defect.
- Validation mode: evidence-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, extra worktrees, or deletion outside this artifact/temp scope.

## Why this is not copied from fleet53

The exact candidate was inspected with `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:<path>` by `validate_static.py`; no mutable parent-checkout Rust source was used. `static/static-checks.json` was regenerated at `2026-11-29T11:39:00.251542Z` from exact `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` content.

A mechanical cross-candidate hash check shows only these lane-relevant files differ from fleet53 `6839679c8d6163bd9a392e397c242a1b385b661f`: `rust/apps/dsh-gpui/src/main.rs, rust/crates/client/ui-tool/src/units/u127a/assembly.rs`. The `main.rs` diff is unrelated to transcript row composition (model catalog/session-panel work), while the `assembly.rs` diff adds only a partial running ask-question summary. Full evidence: `static/lane-file-hash-comparison.json`, `static/fleet53-to-candidate-main.diff`, and `static/fleet53-to-candidate-assembly.diff`. These diffs explain the delta but are not the verdict basis: every predicate below was independently evaluated against `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`.

## Exact-candidate mechanical checks

- `production_render_chat_count`: `0`
- `production_render_chat_node_count`: `0`
- `production_process_group_mentions`: `0`
- `production_chat_projection_mentions`: `0`
- `nested_children_flattened_recursive`: `true`
- `nested_geometry_only_padding`: `true`
- `exact_tool_parent_none_count`: `2`
- `exact_tool_subcalls_empty_count`: `2`
- `generic_has_chevron_down_outline_in_tool_row`: `false`
- `generic_has_hover_in_tool_row`: `false`
- `generic_header_colors_whole_row`: `true`
- `tool_key_includes_seq`: `true`
- `tool_seq_uses_result_or_call_time`: `true`
- `turn_error_disclosure_removed`: `true`
- `turn_toggle_only_insert_remove`: `true`
- `turn_control_has_no_has_content_gate_in_production`: `true`
- `completed_process_groups_bash_only`: `true`
- `completed_process_ignores_step_grouping_settings`: `true`
- `terminal_null_exit_flattened_to_success`: `true`
- `assembly_single_file_body_suppression_absent`: `true`
- `assembly_auto_review_fallback_absent`: `true`
- `assembly_terminal_failure_promotion_absent`: `true`
- `assembly_ask_question_model_absent`: `true`
- `assembly_ask_question_running_summary_partial`: `true`
- `assembly_ask_question_only_summary_used`: `true`
- `tool_row_has_running_text_shimmer`: `false`

Settings-mode keys remain persistence/synchronization only: `transcriptView` count `4`, `collapseTiming` count `3`, `foldedReplies` count `3`. Exact grep evidence is `static/production-integration-grep.txt`.

## Binary freshness and runtime serialization

- Manifest: `/Users/devin/dsh-fleet54-runtime/build-manifest.json`; candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`; build exit `0`; manifest built at `2026-11-29T11:33:17.537254+00:00`.
- Target binary verified: `/tmp/dshcentralrel-target/release/dsh-gpui`; sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`; size `59442784`; sha/size match manifest: `True`/`True`. Target mtime `2026-11-29T11:30:43.799632Z` is earlier than the manifest copy timestamp and is explicitly recorded in `logs/binary-verification.json`.
- Canonical runtime copy verified: `/Users/devin/dsh-fleet54-runtime/dsh-gpui`; sha256 match `True`; size match `True`; mtime `2026-11-29T11:33:17.409582Z` exactly matches manifest mtime `2026-11-29T11:33:17.409582+00:00`.
- Binary verification time: `2026-11-29T11:39:00.835333Z`.
- Runtime status: **fresh-binary launch completed; seeded-session click probe was hydration/selection-inconclusive (interaction screenshots byte-identical and transcript did not appear), so row verdicts are static-mechanical**.
- Launch: `2026-11-29T11:41:05.281234Z` pid `43306`, binary `/Users/devin/dsh-fleet54-runtime/dsh-gpui`; backend Ready observed `2026-11-29T11:41:18.452759Z`.
- Process tree terminated: `2026-11-29T11:41:27.783369Z` exit `-15`.
- Screenshot: `2026-11-29T11:41:18.645037Z`, `screenshots/00-launch.png`, sha256 `8e23df7b735352b8b68da96609dce29179381c4bd9aa37e18df391bc9cf41e52`, bytes `1499467`.
- Screenshot: `2026-11-29T11:41:23.357266Z`, `screenshots/02-first-session-row.png`, sha256 `b86f28518f11753cd7d4e1e116aa6a72b829af1ac8c0e45c4433936ee784aca3`, bytes `1498084`.
- Screenshot: `2026-11-29T11:41:27.579911Z`, `screenshots/02-second-session-row.png`, sha256 `b86f28518f11753cd7d4e1e116aa6a72b829af1ac8c0e45c4433936ee784aca3`, bytes `1498084`.
- Lock acquired: `2026-11-29T11:41:05.281053Z`; lock released: `2026-11-29T11:41:27.784412Z` after process-tree termination.
- Runtime interaction result: the two post-click screenshots are byte-identical and the transcript never appears; the screenshot menu bar still belongs to System Settings. Treat this as probe activation/selection inconclusive, not as a row-parity defect and not as evidence against the exact-source defects.
- Lock discipline: the lane used only `mkdir /tmp/dsh54-runtime-lock` in its own runtime waiter, wrote owner/pid when acquired, never stole another lane's lock, and bounded every waiter. `logs/runtime-actions.jsonl` transparently records an initial 240-second waiter timeout before the successful second waiter; only this lane's own child/process residue was terminated. Runtime state under `/tmp/dsh54-tool-rows-runtime` was deleted after copying only small logs; no binary, node_modules, payload cache, target directory, `.tmp` extraction tree, or large runtime state is in artifacts.
- Runtime impact on verdict: none. Even a fully hydrated screenshot could not overturn exact production-source facts such as zero `render_chat`/process-group integration, mutable expansion keys, discarded nested identity, absent hover preview, absent running shimmer, or the assembly regressions.

## Defect matrix summary

Full reproduction steps, oracle references, exact candidate references, and machine-readable evidence links are in `pass-fail-matrix.json`.

| id | severity | fleet45/fleet53 classification | surface | exact-candidate finding |
|---|---:|---|---|---|
| TOOLROWS-002 | major | residual | chat nested tool rows | Nested subcalls are still recursively emitted as sibling flat rows and indented only by depth*16px padding; the oracle nested bordered subCalls container remains absent. |
| TOOLROWS-003 | major | residual | chat nested tool identity | exact_tool_block still hard-codes parent_call_id: None twice and sub_calls: Vec::new() twice, discarding nested parent/child identity whenever exact tool blocks are reconstructed. |
| TOOLROWS-004 | major | residual | generic tool row disclosure affordance | Collapsed expandable rows still always use the business glyph and have no hover down-chevron preview or hover color transition. Exact-candidate tool_row contains no chevron-down-outline, hover, on_hover, or group_hover in its row chrome. |
| TOOLROWS-005 | major | residual | tool row error/stopped state color | row_color red/warning is still applied to the entire header and inherited by the leading glyph/title. Oracle keeps row chrome in the normal inherited color and colors only the collapsed summary segment. |
| TOOLROWS-008 | major | residual | tool row expansion persistence | Expansion keys still include mutable row seq (tool:{seq}:{call_id}); seq switches from call.time to result_seq when the result arrives, losing manual expansion state. |
| TOOLROWS-009 | major | residual/changed-not-fixed | whole-turn process disclosure | Production still lacks the oracle foldable+hasContent+alwaysOpen gate. Every completed turn row receives disclosure interaction without a content check, while stopped/error rows remove the control instead of retaining disabled always-open chrome. The corrected u126a/u115a implementation exists but is not used by production main.rs. |
| TOOLROWS-010 | critical | residual/changed-not-fixed | process/activity group rows integration | Production GPUI transcript still bypasses oracle process-group/activity-row composition: exact main.rs has zero render_chat, render_chat_node, process_group, and ChatProjection references. The candidate still has only a bash-only completed-turn regrouping hack inside completed_process_rows and leaves transcriptView/collapseTiming/foldedReplies as settings-surface state; the fuller u115a/u116b process composition remains unwired. |
| TOOLROWS-011 | major | residual | inner tool disclosure reset on turn fold | Turn toggling still only inserts/removes the turn key in process_open_rows and never advances a reset generation or removes inner row keys; manually expanded inner rows remain expanded after collapse/reopen. |
| TOOLROWS-012 | major | residual | terminal rows explicit null exit | terminal_failed still calls exit_code.flatten(), discarding the explicit-null state. An output ending in [exit code: null] is treated as success instead of oracle failure/noExitCode capsule. |
| TOOLROWS-013 | major | new-post-fleet45-regression-residual | single-file tool expansion body | The post-fleet45 regression remains: assemble_tool_row passes base.body_raw unconditionally and contains no single_file suppression. Single-file read/write/edit rows can expose the raw JSON args body even though the oracle suppresses it because the path link/card is the only args interaction. |
| TOOLROWS-014 | critical | new-post-fleet45-regression-residual | Auto Review denied tool rows | The post-fleet45 regression remains: assembly does not detect/localize auto_review_denial, does not suppress specialized cards or raw input, and does not replace output/error summary with the oracle denial copy. The data is still derived in row.rs but dropped by assembly. |
| TOOLROWS-015 | major | new-post-fleet45-regression-residual | terminal-backed row failure state | The post-fleet45 regression remains: assembly passes base.state directly and never promotes an otherwise successful terminal result with nonzero exit/signal to ToolRowState::Error. The terminal card/badge logic still recognizes nonzero/signal, but the oracle row state/status no longer matches. |
| TOOLROWS-016 | major | new-post-fleet45-regression-changed-not-fixed-partial | ask_user_question tool rows | 4e9cc501 changed but did not fix this regression. assembly now calls ask_question_row_model only for a Running ask_user_question and only copies its summary; it passes AskQuestionInputs::default(), discards state/transcript/action, still hard-codes ask_question: None, and leaves settled/cancelled/interrupted/pending rows on the generic row path. Oracle renders answered/unanswered transcripts, waiting/pending/cancelled/interrupted summaries, and panel actions through the keyed toolview. |
| TOOLROWS-017 | minor | new-post-fleet45-regression-residual | running tool-row shimmer/timing animation | Exact 4e9cc501 tool_row computes/passes running state but renders title and summary as plain SharedString values; no text_shimmer use exists in u127a render. Oracle DisclosureRow wraps title/collapsed content in TextShimmer active={running}, producing the running activity highlight. |

## Passes / fixed-or-unchanged surfaces

- **trajectory/activity ledger integration** — `pass-remains-pass`: Production wiring remains present: dsh-client-ui-trajectory dependency, NativeSessionView::Trajectory, and trajectory_table clone are still in exact main/Cargo sources. Evidence: static/static-checks.json.
- **tool variant icons** — `pass-remains-pass`: u127a icon_name still maps search/read/bash/write/edit/code/others to the oracle-shaped glyph names. Evidence: static/rust-tool-icons.txt, static/oracle-tool-icons.txt, static/static-checks.json.
- **whole-turn elapsed duration basics** — `pass-remains-pass`: completed_turn_rows still uses a minimum one-second duration and suppresses duration for stopped/error turns. This does not mitigate the disclosure-gate failure TOOLROWS-009. Evidence: static/rust-main-completed-process-rows.txt, static/oracle-turn-process.txt.
- **terminal failure predicate inside expanded card for nonzero/signal** — `pass-remains-pass-partial`: Nonzero/signal settled executions still affect terminal card failure coloring and exit labels; explicit null remains TOOLROWS-012 and whole-row state promotion regressed as TOOLROWS-015. Evidence: static/rust-u127a-terminal.txt, static/oracle-terminal.txt.
- **ask_user_question running summary text** — `changed-improved-but-insufficient`: New in 4e9cc501: a running ask_user_question row copies ask.waiting from ask_question_row_model. This is only a partial summary improvement and does not close TOOLROWS-016 because the specialized render model, inputs, transcripts, state transitions, and panel actions remain absent. Evidence: static/rust-u127a-assembly.txt, static/fleet53-to-candidate-assembly.diff, static/static-checks.json.

Important narrowing: the terminal pass is partial. Nonzero/signal terminal executions still receive failure treatment inside the expanded terminal card, but explicit null exit remains `TOOLROWS-012`, and whole-row failure-state promotion regressed as `TOOLROWS-015`. The ask-question running-summary improvement is likewise only a narrow partial improvement and does not close `TOOLROWS-016`.

## Artifact inventory

- `pass-fail-matrix.json` — machine-readable defect/pass matrix with reproduction steps and exact oracle/candidate file-line references.
- `static/static-checks.json` — mechanical exact-commit predicates.
- `static/*.txt` — line-numbered exact candidate and oracle excerpts.
- `static/production-integration-grep.txt` — exact `git grep` output for production integration/settings keys.
- `static/lane-file-hash-comparison.json` — fleet53/candidate exact-file hashes.
- `static/fleet53-to-candidate-assembly.diff`, `static/fleet53-to-candidate-main.diff`, and `static/fleet53-main-diff-rowterm-grep.txt` — exact fleet53-to-candidate lane deltas and row-term absence evidence.
- `logs/binary-verification.json`, `logs/runtime-summary.json`, `logs/runtime-actions.jsonl`, `logs/runtime-lock-final.json` — freshness/serialization evidence.
- `commands.txt` — principal exact commands.
- `validate_static.py`, `build_matrix.py`, `write_reports.py`, `scripts/` — small reproducibility scripts only.

## Bottom line

The exact central4e9c candidate still fails tool/activity-row oracle parity. The critical production bypass (`TOOLROWS-010`) remains: production uses flat browser rows plus a bash-only grouping hack and never invokes the oracle-shaped process composition. Fleet45 nested/disclosure/expansion/error-color/terminal-null defects remain residual. The post-fleet45 assembly/render simplification still regresses single-file raw-input suppression, Auto Review denial presentation, terminal row error promotion, ask-user-question rows, and running shimmer. The only lane-relevant forward motion is partial: running `ask_user_question` rows now use the waiting summary, but the specialized row model remains absent.
