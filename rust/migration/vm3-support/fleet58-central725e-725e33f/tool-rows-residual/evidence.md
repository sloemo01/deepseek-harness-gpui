# fleet58 tool-rows-residual validation evidence

## Scope and verdict

- Lane: `tool-rows-residual` — tool/activity rows collapse/expand, nested rows, timing/icons/errors, process rows, and ask-question row/bubble behavior versus the TypeScript/React oracle.
- Exact candidate validated: `725e33f29b3c3e336fa9aade145c7de68d95701b` (direct central `gpui-rust-rewrite`; subject `Embed WebKit in the native Browser sidebar`, committed 2026-11-29T06:16:54-08:00).
- Immediate prior baseline: fleet57 `4265dcaee0524760e053106a80a1dab890e3831f` at `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/tool-rows-residual`, used only as prior-candidate evidence; all decisive predicates were regenerated against exact `725e33f2` with `git show`.
- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; oracle dirty: `false`.
- Verdict: **fail**. `14` oracle-parity defects remain residual at exact 725e33f2. No fleet57 defect revalidated as fixed.
- Validation mode: evidence-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, extra worktrees.

## Why this is not copied from fleet57

`validate_static.py` read exact candidate content with `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:<path>` and regenerated line-numbered excerpts plus machine predicates. Unlike fleet57 (where every lane file was byte-identical to its predecessor), four lane files **did change** between 4265dcae and 725e33f2 (`static/lane-file-hash-comparison.json`):

- `rust/apps/dsh-gpui/src/main.rs` — incremental `SessionEventWindowUpdate` streaming application, idle-redraw reduction, WebKit browser sidebar host, trajectory tail sync (450-line diff; zero hunks touching `tool_row`, `sub_calls`, `parent_call_id`, `process_open_rows`, `completed_process_rows`, or tool row keys — verified by grep of the diff, see `static/fleet57-to-candidate-main.diff`).
- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs` — diff is exclusively the reasoning-row `running` flag for streaming Think shimmer (`static/fleet57-to-candidate-transcript.diff`, 108 lines); no tool-row construction change.
- `rust/crates/client/ui-chat/src/units/u116b/reasoning.rs` — Think disclosure while streaming/scrolling (thinking-rows lane surface).
- `rust/crates/client/ui-chat/src/browser.rs` — browser transcript plumbing.

All tool-row implementation files — u127a `render.rs`/`cards.rs`/`assembly.rs`/`row.rs`/`ask.rs`, u126a `turn_process_view.rs`, u123b `view.rs`, u115a `view.rs`, ui-core `process.rs` — are **byte-identical** to fleet57. Every failing mechanical predicate from fleet57 regenerates identically at exact 725e33f2.

Post-fleet57 central commits considered: `b2188a1ad` live profile model, `642f45c30` standalone Web permission plane, `2df35dd16` workspace pending approvals, `fed1403f6` worker tool metadata/typed sandbox rejections, `acfaf0f45` idle GPUI redraws, `861c7eb2a` incremental native streaming transcript updates, `49280afc1` native workspace-change Web turns, `f9dd80e8d`/`6210fd371` recorded changed-file cards/diffs, `c6581db4d` native Think disclosure, `2a2b8f4ce` DeepSeek auth worker readiness, `13770817c` oracle model-facing tool ordering, `725e33f29` WebKit browser sidebar. Assessment: none touch GPUI tool/activity-row collapse/nesting/timing/icon/error/process composition mechanics; `861c7eb2a` changed *how* transcript events stream in, not *how rows are shaped*; `13770817c`/`fed1403f6` alter upstream payloads, not row rendering.

## Exact-candidate mechanical checks (725e33f2)

| check | exact 725e33f2 value | meaning |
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
| `turn_error_disclosure_removed` | `True` | stopped/error turn rows remove disclosure chrome |
| `turn_control_has_no_has_content_gate_in_production` | `True` | no oracle `hasContent` gate |
| `completed_process_groups_bash_only` | `True` | completed-turn grouping is only consecutive bash |
| `completed_process_ignores_step_grouping_settings` | `True` | oracle step grouping settings not honored |
| `terminal_null_exit_flattened_to_success` | `True` | explicit `[exit code: null]` flattened to success |
| `assembly_single_file_body_suppression_absent` | `True` | no single-file raw-args suppression |
| `assembly_auto_review_fallback_absent` | `True` | no Auto Review denial fallback/copy |
| `assembly_terminal_failure_promotion_absent` | `True` | nonzero/signal terminal result not promoted to row error |
| `tool_row_has_running_text_shimmer` | `False` | running tool-row title/summary static (the new shimmer is reasoning-only) |
| `ask_inputs_default_only` | `True` | projection/inbox facts always default false/None |
| `ask_action_not_copied` | `True` | reopen/review/disabled-review actions dropped |
| `ask_panel_action_not_rendered` | `True` | `panel: None` in transcript rows |

## Defect summary

All 14 fleet57 defects residual-unchanged at 725e33f2: TOOLROWS-002 (nested rows flattened), 003 (nested identity discarded), 004 (no hover chevron affordance), 005 (whole-row error coloring), 008 (mutable expansion keys), 009 (whole-turn process disclosure composition), 010 (process/activity group rows unwired), 011 (no inner disclosure reset), 012 (explicit-null exit flattened), 013 (single-file raw-args not suppressed), 014 (Auto Review denial fallback absent), 015 (terminal failure not promoted to row state), 016 (ask rows input-starved), 017 (no running tool-row shimmer). Full per-defect reproduction, oracle/candidate file-line references, and mechanical evidence in `pass-fail-matrix.json`; oracle references unchanged from fleet57 (oracle HEAD unchanged at `4b399c39`).

## Runtime evidence

- Binary freshness verified at 2026-11-29T14:27:08Z: `/Users/devin/dsh-fleet58-runtime/dsh-gpui` sha256 `fb7cb4cc…945eeda` and size 60798768 match `/Users/devin/dsh-fleet58-runtime/build-manifest.json` (`candidate_commit` 725e33f2, built 2026-11-29T14:26:27Z). Copy in `logs/binary-verification.json`.
- Runtime pass 1 (lock `/tmp/dsh58-runtime-lock` acquired/released per protocol; log `logs/runtime-actions.jsonl`): launched 14:27:46Z, backend ready 14:28:01Z, screenshots `screenshots/00..04`. The seeded fleet57 snapshot session **failed hydration** at 725e33f2 with `session/agent-unavailable: gateway/internal: session validation error: seed request/header at seq 12 must omit empty tools` (visible in `screenshots/01-seeded-session-open.png`) — a runtime-observable tightened seed validation consistent with the post-fleet57 worker tool metadata / oracle tool-ordering work. This is a seed-format artifact, not a product defect in scope for this lane, but it blocked transcript hydration in pass 1.
- Runtime pass 2 (seed patched to omit empty `tools`): queued behind other fleet58 lanes on `/tmp/dsh58-runtime-lock`; see `logs/runtime-driver2.stdout.log` and final status in `logs/runtime-summary.json`/`result.json` runtime fields.
- Runtime interaction is corroborative only; exact-source mechanical evidence owns the parity verdicts.

## Passes / fixed-or-unchanged surfaces

- trajectory/activity ledger integration — pass-remains-pass (dependency, `NativeSessionView::Trajectory`, `trajectory_table` clone present; now also incremental transient-tail streaming).
- tool variant icons — pass-remains-pass (u127a `icon_name` byte-identical to fleet57).
- whole-turn elapsed duration basics — pass-remains-pass.
- terminal failure predicate inside expanded card for nonzero/signal — pass-remains-pass-partial.
- answered ask_user_question separate native reply bubble + copy feedback — pass-remains-pass.
- native Think row disclosure — changed-post-fleet57: now shimmers only the trailing reasoning block while streaming (u115a/u116b diff); belongs to thinking-rows lane, does not close any tool-row defect.
- ask_user_question running/cancelled/answered row text — changed-improved-but-insufficient-remains (TOOLROWS-016 open).

## Artifact inventory

- `result.json`, `pass-fail-matrix.json`, `evidence.md`, `commands.txt`, `build-manifest-copy.json`
- `static/static-checks.json`, `static/exact-feature-checks.json`, `static/oracle-feature-checks.json`, `static/lane-file-hash-comparison.json`, `static/fleet57-to-candidate-lane-hash-comparison.json`
- `static/*.txt` line-numbered exact-candidate and oracle excerpts; `static/fleet57-to-candidate-*.diff` direct prior-candidate deltas
- `logs/binary-verification.json`, `logs/runtime-summary.json`, `logs/runtime-actions.jsonl`, driver/seed/app logs; `screenshots/*.png`
- `validate_static.py`, `build_matrix.py`, `scripts/` — small reproducibility scripts only

## Bottom line

Exact central 725e33f2 fails tool/activity-row oracle parity: all 14 fleet57 defects remain residual. Although four lane files changed after fleet57, the diffs are confined to incremental streaming window application, idle redraw reduction, WebKit sidebar hosting, and reasoning-row streaming shimmer; every tool-row implementation file is byte-identical to fleet57 and every failing exact-source mechanical predicate regenerates at 725e33f2: flattened nested rows, discarded nested identity, missing hover chevron/running tool-row shimmer, whole-row error coloring, mutable expansion keys, absent oracle process/activity composition, no inner disclosure reset, explicit-null/nonzero terminal mishandling, missing single-file/Auto Review suppression, and input-starved ask rows.
