# fleet52 tool-rows-residual validation evidence

## Scope and verdict

- Lane: `tool-rows-residual` — tool/activity rows collapse/expand, nested rows, timing, icons, errors, and process rows versus the TypeScript/React oracle.
- Exact candidate validated: `c9ff5b7565c004d124b2c523119c712b01256938` (direct central `gpui-rust-rewrite` snapshot).
- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, clean working tree.
- Verdict: **fail**. All 9 fleet45/fleet48 tracked defects remain **residual** at exact c9ff5b75, and c9ff5b75 introduces **4 new regressions** in the assembled tool-row path. Total defects: **13**.
- Validation mode: evidence-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, extra worktrees, or deletion outside this artifact/temp scope.

## Why this is not copied from fleet45/fleet48

The exact candidate was inspected with `git show c9ff5b7565c004d124b2c523119c712b01256938:<path>`; no mutable parent-checkout source was used for Rust comparison. `extract_validate.py` extracted line-numbered candidate and oracle snippets, hashed lane files, diffed fleet48 to c9ff5b75, and emitted mechanical predicates.

Important c9ff5b75 deltas:

- Lane-owned files **do differ** from fleet48: `rust/apps/dsh-gpui/src/main.rs`, `browser.rs`, `u115a/transcript.rs`, `u115a/view.rs`, `u126a/turn_process_view.rs`, `u127a/assembly.rs`, `u127a/render.rs`, and manifests. See `static/lane-file-hash-comparison.json` and `static/fleet48-to-candidate-lane-diff.txt`.
- c9ff5b75 adds a limited bash-only completed-turn grouping hack in `main.rs:1355-1414` and additional process-composition code in `u115a/view.rs`/`u116b`/`u126a`, but production still does not call it: exact `main.rs` has **zero** `render_chat(`, `render_chat_node`, `process_group`, and `ChatProjection` references (`static/production-integration-grep.txt`).
- `transcriptView`, `collapseTiming`, and `foldedReplies` remain settings-row synchronization/persistence only (`main.rs:7717-7738,7826-7852`), not production row-composition inputs.
- `u127a/assembly.rs` was substantially simplified after fleet48. `static/fleet48-to-candidate-assembly.diff` mechanically shows removal of single-file raw-input suppression, Auto Review denial fallback, terminal failure-state promotion, and ask-question assembly.

## Exact-candidate mechanical checks

`static/static-checks.json` records the decisive facts:

- `production_render_chat_count`: 0
- `production_render_chat_node_count`: 0
- `production_process_group_mentions`: 0
- `production_chat_projection_mentions`: 0
- `transcript_view_mentions_in_main`: 4; `collapse_timing_mentions_in_main`: 3; `folded_replies_mentions_in_main`: 3 — settings/persistence only.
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
- `turn_control_has_no_has_content_gate_in_production`: true
- `completed_process_groups_bash_only`: true
- `completed_process_ignores_step_grouping_settings`: true
- `terminal_null_exit_flattened_to_success`: true
- `assembly_single_file_body_suppression_absent`: true
- `assembly_auto_review_fallback_absent`: true
- `assembly_terminal_failure_promotion_absent`: true
- `assembly_ask_question_absent`: true
- `unused_process_composition_exists_in_view`: true

## Runtime freshness / serialization

- Manifest: `/Users/devin/dsh-fleet52-runtime/build-manifest.json`
- Manifest candidate: exact `c9ff5b7565c004d124b2c523119c712b01256938`; build exit 0.
- Binary: `/Users/devin/dsh-fleet52-runtime/dsh-gpui`
- Manifest/binary build time: `2026-11-29T09:59:45.796335+00:00` (binary mtime `2026-11-29T09:59:45.675407+00:00`).
- Binary sha256: `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`; size `59335840`; both exactly matched the manifest at `2026-11-29T10:06:36.098949Z` (`logs/binary-verification.json`).
- Runtime interaction was **not performed**. `/tmp/dsh52-runtime-lock` was continuously contested by sibling lanes across repeated checks: observed owners included `right-sidebar-start-cards-residual`, `memory-payload-node-attribution`, `memory-base-light`, `stop-click-cancel-residual`, and finally `right-sidebar-panels-residual` pid 93732 at `2026-11-29T10:10:09Z` (`logs/runtime-lock-initial.json`, `logs/runtime-lock-final.txt`). The lock was never stolen and no dsh/dsh-gpui process was launched by this lane.
- Because there was no launch, there are no fresh screenshots, launch time, or screenshot time. `result.json` leaves `binary_built_at` empty as required for static-only/blocked runtime evidence; the verified build timestamp remains recorded here and in logs.
- Runtime blockage does not weaken the verdict: the decisive failures are exact production-source/oracle composition mismatches. A smoke screenshot could not overturn zero production process-composition integration, mutable expansion keys, absent hover/chevron behavior, discarded nested identity, or the assembly regressions.

## Defect matrix summary

Full machine-readable detail, reproduction steps, oracle/candidate references, and artifact links are in `pass-fail-matrix.json`.

| id | severity | classification | surface | exact-candidate result |
|---|---:|---|---|---|
| TOOLROWS-002 | major | residual | nested tool rows | Children still recursive sibling rows with only `depth*16px` padding; no oracle bordered nested container. |
| TOOLROWS-003 | major | residual | nested tool identity | `parent_call_id: None` and empty `sub_calls` still hard-coded in exact blocks. |
| TOOLROWS-004 | major | residual | collapsed disclosure affordance | No hover down-chevron preview or hover transition in candidate generic tool rows. |
| TOOLROWS-005 | major | residual | error/stopped color | Error/warning color still applies to whole row icon/title rather than only summary. |
| TOOLROWS-008 | major | residual | expansion timing/persistence | `tool:{seq}:{call_id}` still uses mutable seq that changes on result arrival. |
| TOOLROWS-009 | major | residual | whole-turn process disclosure | No production foldable/hasContent/alwaysOpen gate; error/stopped rows remove control instead of disabled always-open chrome. |
| TOOLROWS-010 | critical | residual | process/activity group integration | Production still bypasses oracle process-group composition entirely; c9ff only adds bash-only flat grouping and leaves fuller implementation unwired. |
| TOOLROWS-011 | major | residual | inner disclosure reset on fold | Turn toggle only inserts/removes the turn key; inner expanded keys persist. |
| TOOLROWS-012 | major | residual | explicit null terminal exit | `flatten()` still discards explicit null, misclassifying `[exit code: null]` as success. |
| TOOLROWS-013 | major | new | single-file expansion body | c9ff assembly now passes `base.body_raw` unconditionally; oracle suppresses raw args for single-file rows. |
| TOOLROWS-014 | critical | new | Auto Review denied rows | c9ff assembly drops the oracle generic fallback/denial copy and no longer suppresses specialized payloads/raw input. |
| TOOLROWS-015 | major | new | terminal-backed failure state | c9ff assembly no longer promotes nonzero/signal terminal results to row Error state. |
| TOOLROWS-016 | major | new | ask_user_question rows | c9ff assembly hard-codes `ask_question: None`; specialized question transcripts/actions are unwired. |

## Pass surfaces

Four narrower surfaces remain pass-shaped or partially pass-shaped: trajectory/activity ledger wiring, tool variant icon mapping, whole-turn elapsed-duration basics, and nonzero/signal failure handling inside the expanded terminal card. These do not mitigate the 13 failures. Notably, two fleet48 pass surfaces (single-file suppression and terminal row-state promotion) are no longer passes at c9ff5b75 and are now TOOLROWS-013/015.

## Artifact inventory

- `result.json` — structured lane verdict.
- `pass-fail-matrix.json` — machine-readable defects, passes, reproduction steps, oracle refs, candidate refs, classification.
- `extract_validate.py` — exact extraction/check script used for this lane.
- `commands.txt` — principal exact command families.
- `static/static-checks.json` — exact-candidate mechanical booleans/counts.
- `static/lane-file-hash-comparison.json` — sha256 comparison across fleet48/c9ff for lane-relevant files.
- `static/rust-*.txt` — line-numbered exact-candidate source excerpts.
- `static/oracle-*.txt` — line-numbered oracle excerpts at oracle HEAD.
- `static/production-integration-grep.txt` — exact grep evidence for missing production composition and settings-only mentions.
- `static/fleet48-to-candidate-*.txt/diff` — exact c9ff delta evidence.
- `logs/binary-verification.json` — fresh binary manifest/hash/mtime verification.
- `logs/runtime-lock-initial.json`, `logs/runtime-lock-final.txt` — serialization-lock ownership evidence.
- `logs/extract-validate-output.json` — extraction script output.

No binaries, node_modules, isolated-home payload caches, `.tmp` extraction trees, target directories, or large runtime state were copied into artifacts.

## Bottom line

Central c9ff5b75 changed this lane materially but did not fix the oracle parity contract. The production GPUI transcript still uses a lossless flat-row path with mutable expansion identity and only a bash-only completed-turn grouping approximation. The richer process composition and corrected turn-process footer exist in Rust source but remain unwired. Meanwhile the c9ff assembly simplification regressed four fleet48-fixed tool-row behaviors. The lane fails with 13 exact defects.
