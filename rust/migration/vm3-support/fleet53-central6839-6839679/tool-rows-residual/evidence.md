# fleet53 tool-rows-residual validation evidence

## Scope and verdict

- Lane: `tool-rows-residual` — tool/activity rows collapse/expand, nested rows, timing, icons, errors, and process rows versus the TypeScript/React oracle.
- Exact candidate validated: `6839679c8d6163bd9a392e397c242a1b385b661f` (direct central `gpui-rust-rewrite` snapshot).
- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; oracle dirty: `False`.
- Verdict: **fail**. `14` oracle-parity defects are present: all 9 fleet45 row defects remain residual or changed-but-not-fixed, and 5 post-fleet45 regressions remain in the exact candidate. No fleet45 defect revalidated as fixed.
- Validation mode: evidence-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, extra worktrees, or deletion outside this artifact/temp scope.

## Why this is not copied from older fleets

The exact candidate was inspected with `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>` by `extract_validate.py`; no mutable parent-checkout Rust source was used. `static/static-checks.json` was regenerated at `2026-11-29T11:02:35.474590Z` from exact `6839679c8d6163bd9a392e397c242a1b385b661f` content.

A cross-candidate hash check shows every lane-relevant production file is byte-identical to fleet52 `c9ff5b7565c004d124b2c523119c712b01256938` (`static/lane-file-hash-comparison.json`; `static/fleet52-to-candidate-lane-diff.txt` is empty). That explains why the fleet52 defect shape is unchanged, but it is not the basis of the verdict: each predicate below was independently evaluated against `6839679c8d6163bd9a392e397c242a1b385b661f`. A fleet45-to-candidate assembly/render diff is retained as `static/fleet45-to-candidate-assembly-render.diff` to show the post-fleet45 regressions directly.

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
- `assembly_ask_question_absent`: `true`
- `tool_row_has_running_text_shimmer`: `false`

Settings-mode keys remain persistence/synchronization only: `transcriptView` count `4`, `collapseTiming` count `3`, `foldedReplies` count `3`. Exact grep evidence is `static/production-integration-grep.txt`.

## Binary freshness and runtime serialization

- Manifest: `/Users/devin/dsh-fleet53-runtime/build-manifest.json`; candidate `6839679c8d6163bd9a392e397c242a1b385b661f`; build exit `0`; manifest built at `2026-11-29T10:56:56.692688+00:00`.
- Target binary verified: `/tmp/dshcentralrel-target/release/dsh-gpui`; sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`; size `59335328`; sha/size match manifest: `True`/`True`. Target mtime `2026-11-29T10:54:23.669969Z` is earlier than the manifest copy timestamp and is explicitly recorded in `logs/binary-verification.json`.
- Canonical runtime copy verified: `/Users/devin/dsh-fleet53-runtime/dsh-gpui`; sha256 match `True`; size match `True`; mtime `2026-11-29T10:56:56.553267Z` exactly matches manifest mtime `2026-11-29T10:56:56.553267+00:00`.
- Binary verification time: `2026-11-29T11:02:36.004926Z`.
- Runtime status: **fresh-binary launch and seeded-session click probe completed; hydration was inconclusive, while row verdicts remain static-mechanical**.
- Final measured launch: `2026-11-29T11:15:50.542538Z` pid `87993`, binary `/Users/devin/dsh-fleet53-runtime/dsh-gpui`; backend Ready `2026-11-29T11:16:02Z` (exact action timestamps in `logs/runtime-actions.jsonl`); process tree finished with exit `-15` at `2026-11-29T11:16:12.057288Z`.
- Final launch screenshot: `2026-11-29T11:16:02.949748Z`, preserved as `screenshots/02-launch-final.png`, sha256 `9b336201e739646f48f9187f1516190a3b51638baec05de9d45b9ccb3fe41d60`, bytes `1494686`. Earlier smoke iterations reused the `00-launch.png` name; their overwritten hashes remain only as historical action records, so the preserved copy is the canonical final launch image.
- Interaction screenshots: `02-first-session-row.png` at `2026-11-29T11:16:07.608249Z` sha256 `98c431df70d8a0d7ca2de7bcd80ce01dafe0ba49ec747f6097edd89953627fd4`; `02-second-session-row.png` at `2026-11-29T11:16:11.851751Z` sha256 `ecae33345b5677fb632af0eba75a58fa65a482826cc38406dced8bc09e5ba9d4`. The first `01-*` click pair used an incorrect y ratio and opened Automation tasks; the corrected `02-*` pair used workspace-row coordinates. The corrected probe selected/hovered the seeded session row, but the transcript viewport remained blank. This is treated as lane fixture hydration-inconclusive evidence, **not** as a product defect and not as evidence against the static defects.
- Lock acquired: `2026-11-29T11:15:50.542252Z`; lock released: `2026-11-29T11:16:12.058491Z` after process-tree termination.
- Lock discipline: the lane used only `mkdir /tmp/dsh53-runtime-lock` in its own runtime waiter, wrote owner/pid when acquired, never stole another lane's lock, and bounded every waiter. `logs/runtime-actions.jsonl` transparently records one early duplicate-waiter cleanup caused by restarting the lane waiter; only this lane's own child/process residue was terminated, and the final measurement above used a single clean waiter. Runtime state under `/tmp/dsh53-tool-rows-runtime` was deleted after copying only small logs; no binary, node_modules, payload cache, target directory, `.tmp` extraction tree, or large runtime state is in artifacts.
- Runtime impact on verdict: none. Even a fully hydrated screenshot could not overturn exact production-source facts such as zero `render_chat`/process-group integration, mutable expansion keys, discarded nested identity, absent hover preview, absent running shimmer, or the assembly regressions.

## Defect matrix summary

Full reproduction steps, oracle references, exact candidate references, and machine-readable evidence links are in `pass-fail-matrix.json`.

| id | severity | fleet45 classification | surface | exact-candidate finding |
|---|---:|---|---|---|
| TOOLROWS-002 | major | residual | chat nested tool rows | Nested subcalls are still recursively emitted as sibling flat rows and indented only by depth*16px padding; the oracle nested bordered subCalls container remains absent. |
| TOOLROWS-003 | major | residual | chat nested tool identity | exact_tool_block still hard-codes parent_call_id: None twice and sub_calls: Vec::new() twice, discarding nested parent/child identity whenever exact tool blocks are reconstructed. |
| TOOLROWS-004 | major | residual | generic tool row disclosure affordance | Collapsed expandable rows still always use the business glyph and have no hover down-chevron preview or hover color transition. Exact-candidate tool_row contains no chevron-down-outline, hover, on_hover, or group_hover in its row chrome. |
| TOOLROWS-005 | major | residual | tool row error/stopped state color | row_color red/warning is still applied to the entire header and inherited by the leading glyph/title. Oracle keeps row chrome in the normal inherited color and colors only the collapsed summary segment. |
| TOOLROWS-008 | major | residual | tool row expansion persistence | Expansion keys still include mutable row seq (tool:{seq}:{call_id}); seq switches from call.time to result_seq when the result arrives, losing manual expansion state. |
| TOOLROWS-009 | major | residual/changed-not-fixed | whole-turn process disclosure | Production still lacks the oracle foldable+hasContent+alwaysOpen gate. Every completed turn row receives disclosure interaction without a content check, while stopped/error rows remove the control instead of retaining disabled always-open chrome. The corrected u126a/u115a implementation exists but is not used by production main.rs. |
| TOOLROWS-010 | critical | residual/changed-not-fixed | process/activity group rows integration | Production GPUI transcript still bypasses oracle process-group/activity-row composition: exact main.rs has zero render_chat, render_chat_node, process_group, and ChatProjection references. The post-fleet45 candidate still has only a bash-only completed-turn regrouping hack inside completed_process_rows and leaves transcriptView/collapseTiming/foldedReplies as settings-surface state; the fuller u115a/u116b process composition remains unwired. |
| TOOLROWS-011 | major | residual | inner tool disclosure reset on turn fold | Turn toggling still only inserts/removes the turn key in process_open_rows and never advances a reset generation or removes inner row keys; manually expanded inner rows remain expanded after collapse/reopen. |
| TOOLROWS-012 | major | residual | terminal rows explicit null exit | terminal_failed still calls exit_code.flatten(), discarding the explicit-null state. An output ending in [exit code: null] is treated as success instead of oracle failure/noExitCode capsule. |
| TOOLROWS-013 | major | new-post-fleet45-regression-residual | single-file tool expansion body | 6839679c regressed the fleet45 fixed surface: assemble_tool_row now passes base.body_raw unconditionally and contains no single_file suppression. Single-file read/write/edit rows can expose the raw JSON args body even though the oracle suppresses it because the path link/card is the only args interaction. |
| TOOLROWS-014 | critical | new-post-fleet45-regression-residual | Auto Review denied tool rows | 6839679c regressed the fleet45 oracle fallback: assembly no longer detects/localizes auto_review_denial, does not suppress specialized cards or raw input, and does not replace output/error summary with the oracle denial copy. The data is still derived in row.rs but dropped by assembly. |
| TOOLROWS-015 | major | new-post-fleet45-regression-residual | terminal-backed row failure state | 6839679c regressed fleet45 row-state promotion: assembly now passes base.state directly and never promotes an otherwise successful terminal result with nonzero exit/signal to ToolRowState::Error. The terminal card/badge logic still recognizes nonzero/signal, but the oracle row state/status no longer matches. |
| TOOLROWS-016 | major | new-post-fleet45-regression-residual | ask_user_question tool rows | 6839679c removed the ask_user_question specialized row assembly: ask_question_row_model/AskQuestionInputs are dead in the crate, assemble_tool_row hard-codes ask_question: None, and no caller supplies question projection inputs. Oracle renders answered/unanswered transcripts, waiting/pending/cancelled/interrupted summaries, and panel actions through the keyed toolview. |
| TOOLROWS-017 | minor | new-post-fleet45-regression-residual | running tool-row shimmer/timing animation | Exact 6839679c tool_row computes/passes running state but renders title and summary as plain SharedString values; no text_shimmer use exists in u127a render. Oracle DisclosureRow wraps title/collapsed content in TextShimmer active={running}, producing the running activity highlight. |

## Passes / fixed-or-unchanged surfaces

- **trajectory/activity ledger integration** — `pass-remains-pass`: Production wiring remains present: dsh-client-ui-trajectory dependency, NativeSessionView::Trajectory, and trajectory_table clone are still in exact main/Cargo sources. Evidence: static/static-checks.json.
- **tool variant icons** — `pass-remains-pass`: u127a icon_name still maps search/read/bash/write/edit/code/others to the oracle-shaped glyph names. Evidence: static/rust-tool-icons.txt, static/rust-tool-icon-render.txt, static/oracle-tool-icons.txt.
- **whole-turn elapsed duration basics** — `pass-remains-pass`: completed_turn_rows still uses a minimum one-second duration and suppresses duration for stopped/error turns. This does not mitigate the disclosure-gate failure TOOLROWS-009. Evidence: static/rust-main-turn-duration.txt, static/oracle-turn-process.txt.
- **terminal failure predicate inside expanded card for nonzero/signal** — `pass-remains-pass-partial`: Nonzero/signal settled executions still affect terminal card failure coloring and exit labels; explicit null remains TOOLROWS-012 and whole-row state promotion regressed as TOOLROWS-015. Evidence: static/rust-u127a-terminal.txt, static/oracle-terminal.txt.

Important narrowing: the terminal pass is partial. Nonzero/signal terminal executions still receive failure treatment inside the expanded terminal card, but explicit null exit remains `TOOLROWS-012`, and whole-row failure-state promotion regressed as `TOOLROWS-015`.

## Artifact inventory

- `pass-fail-matrix.json` — machine-readable defect/pass matrix with reproduction steps and exact oracle/candidate file-line references.
- `static/static-checks.json` — mechanical exact-commit predicates.
- `static/*.txt` — line-numbered exact candidate and oracle excerpts.
- `static/production-integration-grep.txt` — exact `git grep` output for production integration/settings keys.
- `static/lane-file-hash-comparison.json` — fleet52/candidate exact-file hashes.
- `static/fleet45-to-candidate-assembly-render.diff` — post-fleet45 regression diff.
- `logs/binary-verification.json`, `logs/runtime-summary.json`, `logs/runtime-actions.jsonl`, `logs/runtime-lock-final.json` — freshness/serialization evidence.
- `commands.txt` — principal exact commands.
- `extract_validate.py`, `write_reports.py`, `scripts/` — small reproducibility scripts only.

## Bottom line

The exact central6839 candidate still fails tool/activity-row oracle parity. The critical production bypass (`TOOLROWS-010`) remains: production uses flat browser rows plus a bash-only grouping hack and never invokes the oracle-shaped process composition. Fleet45 nested/disclosure/expansion/error-color/terminal-null defects remain residual. The post-fleet45 assembly/render simplification additionally regressed single-file raw-input suppression, Auto Review denial presentation, terminal row error promotion, ask-user-question rows, and running shimmer.
