# fleet48 tool-rows-residual validation evidence

## Scope and verdict

- Lane: `tool-rows-residual` — tool/activity rows collapse/expand, nested rows, timing, icons, errors, and process rows versus the TypeScript/React oracle.
- Exact candidate validated: `95f4830e7a686e3877023d3e25579d64674e42f2` (`devin/vm3-central6eebbc-ui-validation`, central5fb integration).
- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, clean working tree.
- Verdict: **fail**. All 9 fleet45 defects are **residual**; no relevant defect is fixed or stale, and no new lane defect was found.
- Validation mode: evidence-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, extra worktrees, or deletion outside this artifact/temp scope.

## Why the central5fb revalidation is decisive rather than copied

The exact candidate was inspected with `git show 95f4830e7a686e3877023d3e25579d64674e42f2:<path>`. The mechanical comparison in `static/lane-file-hash-comparison.json` covers 30 lane-relevant files: `dsh-gpui` main/Cargo, `browser.rs`, u115a transcript/view, u127a render/cards/assembly/row, ui-core process support, and all u115c/u116b process-composition/rendering files.

Result:

- **0** of those lane-owned files differ from fleet47 candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28`.
- Only `rust/apps/dsh-gpui/Cargo.toml` and `rust/apps/dsh-gpui/src/main.rs` differ from fleet45, and fleet47 already established those hunks were unrelated subagent/workspace wiring; at fleet48 the defect-bearing line regions were extracted again directly from the exact candidate.
- `static/fleet47-to-candidate-lane-diff.txt` is empty for the lane-owned paths. `static/fleet47-to-candidate-full-diff-stat.txt` shows central5fb was broad, but it did not touch u115a/u127a/process-row integration. The only nearby ui-trajectory native delta is cfg/import/web-exposure restructuring (`static/ui-trajectory-delta.txt`), not tool-row composition.

Because the fleet48 exact-commit source was re-grepped and line-numbered, this is not a hand-waved fleet45/fleet47 copy.

## Exact-candidate mechanical checks

`static/static-checks.json` records these exact-candidate facts:

- `production_render_chat_count`: 0
- `production_render_chat_node_count`: 0
- `production_process_group_mentions`: 0
- `transcriptView`: 4 mentions, `collapseTiming`: 3, `foldedReplies`: 3 — settings/persistence only, not row rendering; grep evidence is in `static/production-integration-grep.txt`.
- `nested_children_flattened_recursive`: true
- `nested_geometry_only_padding`: true
- `exact_tool_parent_none_count`: 2
- `exact_tool_subcalls_empty_count`: 2
- `generic_header_colors_whole_row`: true
- `generic_has_chevron_down_outline_in_tool_row`: false
- `generic_has_hover_in_tool_row`: false
- `tool_key_includes_seq`: true
- `tool_seq_uses_result_or_call_time`: true
- `turn_error_disclosure_removed`: true
- `turn_toggle_only_insert_remove`: true
- `terminal_null_exit_flattened_to_success`: true

## Runtime freshness / serialization

- Manifest: `/Users/devin/dsh-fleet48-runtime/build-manifest.json`
- Manifest candidate: exact `95f4830e7a686e3877023d3e25579d64674e42f2`; validation head identical.
- Binary: `/Users/devin/dsh-fleet48-runtime/dsh-gpui`
- Binary built at: `2026-11-29T07:45:08.856644+00:00`
- Binary sha256: `3badb930e7f08847752624f4c18cf145c6b66ebcb6b93257a557f3762c90c8f7`
- Size: `59225152`; hash and size matched the manifest at verification time `2026-11-29T07:49:15Z` (`logs/binary-verification.json`).
- Runtime interaction was **not performed**: `/tmp/dsh48-runtime-lock` was held by live sibling lane `memory-base-light`, pid `53200`, acquired `2026-11-29T07:48:45Z`, confirmed running at the final check (`logs/runtime-lock-final.txt`). The lock was never stolen and no dsh/dsh-gpui process was launched by this lane.
- Because there was no launch, there are no fresh screenshots, launch time, or screenshot time. `result.json` leaves `binary_built_at` empty as required for static-only runtime evidence; the verified build timestamp remains recorded here and in the matrix/logs.
- This runtime blockage does not weaken the verdict: the critical question is oracle composition/rendering logic, and the exact candidate still mechanically lacks production composition and carries identical defect-bearing code. A smoke screenshot could not overturn zero `render_chat`/process-group integration or the extracted source logic.

## Defect matrix summary

Full machine-readable detail, reproduction steps, oracle/candidate references, and artifact links are in `pass-fail-matrix.json`.

| id | severity | fleet45 overlap | surface | exact-candidate result |
|---|---:|---|---|---|
| TOOLROWS-002 | major | residual | nested tool rows | Children still recursive sibling rows with only `depth*16px` padding; no oracle bordered nested container. |
| TOOLROWS-003 | major | residual | nested tool identity | `parent_call_id: None` and empty `sub_calls` still hard-coded in exact blocks. |
| TOOLROWS-004 | major | residual | collapsed disclosure affordance | No hover down-chevron preview or hover transition in candidate tool rows. |
| TOOLROWS-005 | major | residual | error/stopped color | Error/warning color still applies to whole row icon/title rather than only summary. |
| TOOLROWS-008 | major | residual | expansion timing/persistence | `tool:{seq}:{call_id}` still uses mutable seq that changes on result arrival. |
| TOOLROWS-009 | major | residual | whole-turn process disclosure | No oracle foldable/hasContent/alwaysOpen gate; error/stopped rows remove control instead of disabled always-open chrome. |
| TOOLROWS-010 | critical | residual | process/activity group integration | Production still bypasses process-group composition entirely: zero `render_chat`/`render_chat_node`/`process_group` in `main.rs`. |
| TOOLROWS-011 | major | residual | inner disclosure reset on fold | Turn toggle only inserts/removes the turn key; inner expanded keys persist. |
| TOOLROWS-012 | major | residual | explicit null terminal exit | `flatten()` still discards explicit null, misclassifying `[exit code: null]` as success. |

## Pass surfaces

Six fleet45 pass/fixed surfaces remain pass-shaped: trajectory/activity ledger wiring, single-file expansion body suppression, nonzero/signal terminal failure promotion, tool variant icons, elapsed-duration basics, and expanded terminal-card nonzero/signal failure classification. These do not mitigate the nine failures. Details are in `pass-fail-matrix.json`.

## Artifact inventory

- `result.json` — structured lane verdict.
- `pass-fail-matrix.json` — machine-readable defects, passes, reproduction steps, oracle refs, candidate refs, classification.
- `extract_validate.py` — exact extraction/check script used for this lane.
- `static/static-checks.json` — exact-candidate mechanical booleans/counts.
- `static/lane-file-hash-comparison.json` — sha256 comparison across fleet45/fleet47/fleet48 for 30 relevant files.
- `static/rust-*.txt` — line-numbered exact-candidate source excerpts.
- `static/oracle-*.txt` — line-numbered oracle excerpts at oracle HEAD.
- `static/production-integration-grep.txt` — exact grep evidence for unwired process composition/settings-only mentions.
- `static/fleet47-to-candidate-*.txt` — central5fb delta evidence.
- `logs/binary-verification.json` — fresh binary manifest/hash/mtime verification.
- `logs/runtime-lock-final.txt` — final serialization-lock ownership evidence.
- `commands.txt` — principal exact commands.

## Bottom line

Central5fb visual parity work did not touch this lane's defect-bearing production path. The exact candidate still fails oracle parity for tool/activity rows, including the critical unwired process/activity-group composition defect.
