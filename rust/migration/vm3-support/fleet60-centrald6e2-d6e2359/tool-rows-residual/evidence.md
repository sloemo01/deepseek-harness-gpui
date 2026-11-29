# fleet60 tool-rows-residual validation evidence

## Scope and verdict

- Lane: `tool-rows-residual` — tool/activity rows collapse/expand, nested rows, timing/icons/errors, process rows, ask-question rows, and the explicit native Ran-commands row projection versus the TypeScript/React oracle.
- Exact candidate validated: `d6e23593aa48c69ef4e823a842eaddb61d2ad200` (direct central `gpui-rust-rewrite`; subject `docs: readme progress — fusion wave-2 (ask-question, permissions, think rows)`, committed 2026-11-29T07:16:08-08:00).
- Prior baseline: fleet58 `725e33f29b3c3e336fa9aade145c7de68d95701b` at `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/tool-rows-residual`, used only as prior-candidate evidence; every decisive predicate was regenerated against exact `d6e23593` with `git show`.
- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; oracle dirty: `false` (unchanged since fleet58 — oracle file/line references remain exact).
- Verdict: **fail**. `14` oracle-parity defects remain residual at exact d6e23593. No fleet58 defect revalidated as fixed; none regressed further; no new defects observed in lane surface.
- Validation mode: evidence-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, extra worktrees.

## Why this is not copied from fleet58

`validate_static.py` read exact candidate content with `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:<path>` and regenerated line-numbered excerpts plus machine predicates. Between 725e33f2 and d6e23593 exactly **one** lane file changed (`static/lane-file-hash-comparison.json`):

- `rust/apps/dsh-gpui/src/main.rs` — 172 insertions / 29 deletions across 14 hunks. Diff hunk inspection (`static/fleet58-to-candidate-main.diff`) shows the changes are: browser workspace storage scoping (`browser_workspace_key`, `active_browser_workspace`, `ensure_browser_view`; post-fleet58 commit `2157b8122`), terminal session sync ordering / login-shell-first (`4a8572812`), workspace review controls/appearance card test helpers (`9f0026b70`, `bb963a812`), and settings-namespace/terminal ownership tests. A grep of the full diff for `tool_row|sub_calls|parent_call_id|process_open_rows|completed_process_rows|format!("tool:|text_shimmer|chevron|process_group|render_chat` returns **zero** added/removed lines.

All tool-row implementation files — u127a `render.rs`/`cards.rs`/`assembly.rs`/`row.rs`/`ask.rs`, u126a `turn_process_view.rs`, u123b `view.rs`, u115a `transcript.rs`/`view.rs`, u116b, ui-core `process.rs` — are **byte-identical** to fleet58. Every failing mechanical predicate from fleet58 regenerates identically at exact d6e23593 (`static/static-checks.json` is value-identical to the fleet58 run modulo commit metadata — verified by diff, zero predicate differences).

Post-fleet58 central commits considered: `e5a7c9015` permission rules in worker runtime context, `2157b8122` Browser storage scoping, `baf4c68d1` provider models, `d665758ea`/`b87ee1023` terminal/settings tests, `9c9957240` time-context system reminder, `7affb5f75` Account indicator, `bb963a812` Appearance cards, `9f0026b70` workspace review controls/preview sizing, `4a8572812` login-shell ordering, `d6e23593` docs. Assessment: none touch GPUI tool/activity-row collapse/nesting/timing/icon/error/process composition mechanics; the fusion wave-2 work named in the docs commit (ask-question, permissions, think rows) did not alter the u127a/u123b/u115a lane files, which remain byte-identical.

## Exact-candidate mechanical checks (d6e23593)

| check | exact d6e23593 value | meaning |
|---|---:|---|
| `production_render_chat_count` | `0` | production transcript does not call oracle-shaped `render_chat` |
| `production_render_chat_node_count` | `0` | production transcript does not call `render_chat_node` |
| `production_process_group_mentions` | `0` | production `main.rs` does not compose oracle process groups |
| `production_chat_projection_mentions` | `0` | production `main.rs` does not use `ChatProjection` |
| `nested_children_flattened_recursive` | `true` | child calls emitted recursively as sibling rows |
| `nested_geometry_only_padding` | `true` | nesting is `depth * 16px` left padding only |
| `exact_tool_parent_none_count` | `2` | exact reconstruction drops parent identity twice |
| `exact_tool_subcalls_empty_count` | `2` | exact reconstruction drops children twice |
| `generic_has_chevron_down_outline_in_tool_row` | `false` | no oracle collapsed-hover chevron preview |
| `generic_has_hover_in_tool_row` | `false` | no oracle hover transition in row chrome |
| `generic_header_colors_whole_row` | `true` | error/warning color hits the whole header |
| `tool_key_includes_seq` | `true` | expansion key includes mutable row sequence (main.rs:20273) |
| `tool_seq_uses_result_or_call_time` | `true` | sequence changes when result arrives |
| `turn_error_disclosure_removed` | `true` | stopped/error turn rows remove disclosure chrome |
| `turn_control_has_no_has_content_gate_in_production` | `true` | no oracle `hasContent` gate |
| `completed_process_groups_bash_only` | `true` | completed-turn grouping is only consecutive bash |
| `completed_process_ignores_step_grouping_settings` | `true` | oracle step grouping settings not honored |
| `terminal_null_exit_flattened_to_success` | `true` | explicit `[exit code: null]` flattened to success |
| `assembly_single_file_body_suppression_absent` | `true` | no single-file raw-args suppression |
| `assembly_auto_review_fallback_absent` | `true` | no Auto Review denial fallback/copy |
| `assembly_terminal_failure_promotion_absent` | `true` | nonzero/signal terminal result not promoted to row error |
| `tool_row_has_running_text_shimmer` | `false` | running tool-row title/summary static |
| `ask_inputs_default_only` | `true` | projection/inbox facts always default false/None |
| `ask_action_not_copied` | `true` | reopen/review/disabled-review actions dropped |
| `ask_panel_action_not_rendered` | `true` | `panel: None` in transcript rows |

## Native Ran-commands row projection — explicit pairing with oracle transcript evidence

Full paired excerpts in `static/ran-commands-pairing.txt`. Summary:

- Native (exact d6e23593, `rust/apps/dsh-gpui/src/main.rs:1270-1331` `completed_process_rows`, projection pinned by the in-tree unit test at main.rs:23556-23595): only consecutive `Row::Tool { name == "bash" }` rows inside a completed turn collapse into one flat `Row::Process { title: "Ran commands", calls: N, activity: Commands }`; expanding the group pushes member bash rows **flat as siblings** after the group row; the group only exists while the whole-turn disclosure key is open, and no oracle-style whole-turn `Completed in <duration>` process row wraps it in production (`production_process_group_mentions = 0`).
- Oracle transcript evidence (`snapshots/web/minimal-preset/ui.expected.md:13-19`, recorded oracle UI tree): hierarchy is `Completed in {{duration}}` turn row → nested `Ran commands` group row → nested individual `Bash …` row, each inside its parent disclosure; `snapshots/web/bash-abort-row/ui.expected.md:13-19` shows the same nesting for failed/aborted rows (`Failed Bash Error: tool call aborted` inside the group). Oracle group composition (`process-groups.ts:121-170`) keeps stable group identity across rebuilds and groups **mixed** in-process nodes of any tool kind; `process-activity.ts:134-170` ranks mixed activity kinds by count recursively over subcalls.
- Verdict: the native projection matches the oracle only in the narrowest surface (a commands-only group label exists); hierarchy (flat vs nested), grouping scope (bash-only vs mixed-kind), identity stability (mutable seq key vs stable member identity), turn-row composition, and settings honoring all diverge — defects TOOLROWS-008/009/010 remain residual.

## Defect summary

All 14 fleet58 defects residual-unchanged at d6e23593: TOOLROWS-002 (nested rows flattened), 003 (nested identity discarded), 004 (no hover chevron affordance), 005 (whole-row error coloring), 008 (mutable expansion keys), 009 (whole-turn process disclosure composition), 010 (process/activity group rows unwired), 011 (no inner disclosure reset), 012 (explicit-null exit flattened), 013 (single-file raw-args not suppressed), 014 (Auto Review denial fallback absent), 015 (terminal failure not promoted to row state), 016 (ask rows input-starved), 017 (no running tool-row shimmer). Full per-defect reproduction, oracle/candidate file-line references, and mechanical evidence in `pass-fail-matrix.json`; oracle references unchanged from fleet58 (oracle HEAD unchanged at `4b399c39`). fleet45 overlap classification: every overlapping defect remains `residual` (none fixed, none stale).

## Runtime evidence

- Binary freshness verified at 2026-11-29T15:24:28Z (static pass) and again inside each driver run: `/Users/devin/dsh-fleet60-runtime/dsh-gpui` sha256 `15935f99…f41e4f892`, size 60899936, mtime 2026-11-29T15:20:18Z all match `/Users/devin/dsh-fleet60-runtime/build-manifest.json` (`candidate_commit` d6e23593, built 2026-11-29T15:20:18.665153+00:00, build exit 0). Copy in `logs/binary-verification.json`.
- Runtime pass 1 (driver2): lock acquired after one 900 s timeout cycle (heavy 40-lane contention, `logs/runtime-actions.jsonl`); launched 15:44:10Z, backend ready 15:44:22Z. The seeded session opened but hydration was rejected: `seed request/header at seq 12 has invalid data: invalid request/header payload: invalid type: string "[]", expected a sequence` — the fleet58-inherited seed emits `"tools":"[]"` as a *string* through quoted `{{tools}}` token substitution. Seed-format artifact, not a product defect in lane scope (screenshots 01–04 of that pass are identical because the transcript never hydrated).
- Runtime pass 2 (driver3, seed fixed to omit/normalize the stringified empty `tools`): launched 15:48:27Z, backend ready ~15:48:43Z, session **hydrated successfully** (`logs/seed.stdout.log`, 32 events). `screenshots/01-seeded-session-open.png` shows the collapsed completed turn `Completed in 1s` with three flat Context-injection sibling rows; `screenshots/03-after-tool-row-probe.png` (post-click expansion) shows the decisive corroboration: rows appear as **flat siblings** — Think; a **whole-row-red** `Tool call · Error: Cannot present missing.txt…` row; a flat `Ran commands` group row; a **depth-indented nested** `Tool call · present {"files":…}` child row carrying raw JSON args in its collapsed summary; a whole-row-red `# Code · Error: code run failed (exception): AFTER_PRESENT` row; Think. Lock released 15:48:56Z; process tree killed; temp state removed.
- Same-session oracle transcript evidence (`snapshots/web/present/ui.expected.md:13-28`, copy in `static/oracle-present-snapshot-ui.txt` — the seed *is* the oracle's own recorded session): the oracle nests a mixed-activity group row `Called tools, ran code, ran commands` *inside* the `Completed in {{duration}}` turn row, renders failure as a small `Failed` status segment rather than whole-row red, and uses semantic row titles (`Present files Delivered report.txt, 说明.txt`, `Bash Write DELIVERED_REPORT and DELIVERED_NOTE to files`). Direct visual/mechanical divergence corroborated at exact d6e23593 for TOOLROWS-002/003/005/009/010/013.
- Runtime interaction is corroborative; exact-source mechanical evidence owns the parity verdicts.

## Passes / fixed-or-unchanged surfaces

- trajectory/activity ledger integration — pass-remains-pass (`NativeSessionView::Trajectory`, `trajectory_table` clone present).
- tool variant icons — pass-remains-pass (u127a `icon_name` byte-identical).
- whole-turn elapsed duration basics — pass-remains-pass.
- terminal failure predicate inside expanded card for nonzero/signal — pass-remains-pass-partial.
- answered ask_user_question separate native reply bubble + copy feedback — pass-remains-pass.
- native Think row disclosure — unchanged-since-fleet58 (thinking-rows lane surface).
- ask_user_question running/cancelled/answered row text — unchanged-insufficient-remains (TOOLROWS-016 open).

## Artifact inventory

- `result.json`, `pass-fail-matrix.json`, `evidence.md`, `commands.txt`, `build-manifest-copy.json`
- `static/static-checks.json`, `static/exact-feature-checks.json`, `static/oracle-feature-checks.json`, `static/lane-file-hash-comparison.json`, `static/main-rs-line-verification.json`, `static/ran-commands-pairing.txt`, `static/oracle-present-snapshot-ui.txt`
- `static/*.txt` line-numbered exact-candidate and oracle excerpts; `static/fleet58-to-candidate-*.diff` direct prior-candidate deltas
- `logs/binary-verification.json`, `logs/runtime-summary.json`, `logs/runtime-actions.jsonl`, driver/seed/app logs; `screenshots/00..04` (driver3 hydrated pass)
- `validate_static.py`, `build_matrix.py`, `scripts/` — small reproducibility scripts only

## Bottom line

Exact central d6e23593 fails tool/activity-row oracle parity: all 14 fleet58 defects remain residual. The only lane file that changed after fleet58 (main.rs) carries browser storage scoping, terminal sync/login-shell ordering, and appearance/workspace-review test changes with zero hunks in tool-row mechanics; every tool-row implementation file is byte-identical to fleet58 and every failing exact-source mechanical predicate regenerates at d6e23593: flattened nested rows, discarded nested identity, missing hover chevron/running tool-row shimmer, whole-row error coloring, mutable expansion keys, absent oracle process/activity composition, no inner disclosure reset, explicit-null/nonzero terminal mishandling, missing single-file/Auto Review suppression, input-starved ask rows, and a Ran-commands projection that is flat, bash-only, mutable-keyed, and unwrapped by the oracle whole-turn process row.
