#!/usr/bin/env python3
"""Write fleet57 evidence.md and result.json from exact static/runtime artifacts."""
import json, pathlib
from datetime import datetime, timezone
A=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/tool-rows-residual')
M=json.loads((A/'pass-fail-matrix.json').read_text())
B=json.loads((A/'logs/binary-verification.json').read_text())
C=M['central_commit']
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
actions=[]
ap=A/'logs/runtime-actions.jsonl'
if ap.exists(): actions=[json.loads(l) for l in ap.read_text().splitlines() if l.strip()]
runtime={}
rp=A/'logs/runtime-summary.json'
if rp.exists(): runtime=json.loads(rp.read_text())
else: runtime={'status':'blocked-lock-contention-no-launch-static-verdict-conclusive' if actions else 'runtime-not-attempted','note':'runtime lock was never acquired; no dsh-gpui process was launched by this lane'}
waits=[a for a in actions if a.get('action')=='runtime_lock_wait']
shots=[a for a in actions if a.get('action')=='screenshot']
launch=next((a for a in actions if a.get('action')=='launch'),{})
ready=next((a for a in actions if a.get('action')=='backend_ready'),{})
lockacq=next((a for a in actions if a.get('action')=='runtime_lock_acquired'),{})
lockrel=next((a for a in actions if a.get('action')=='runtime_lock_released'),{})
fin=next((a for a in actions if a.get('action')=='process_tree_finished'),{})
verified=next((a for a in actions if a.get('action')=='binary_verified'),{})
# Merge runtime into matrix for a single machine-readable source.
M['runtime']=runtime
M['generated_at']=utc()
(A/'pass-fail-matrix.json').write_text(json.dumps(M,indent=2,sort_keys=True)+'\n')
def row(d):
    return f"| {d['id']} | {d['severity']} | {d['classification']} | {d['surface']} | {d['finding']} |"
rows='\n'.join(row(d) for d in M['defects'])
passlines='\n'.join(f"- **{p['surface']}** — `{p['classification']}`: {p['note']}" for p in M['passes'])
postcommits='\n'.join(f"  - `{x}`" for x in M['fleet56_delta']['commits'])
shotlines='\n'.join(f"  - `{s['file']}` captured `{s['captured_at']}`, sha256 `{s['sha256']}`, bytes `{s['bytes']}`" for s in shots) or '  - No runtime screenshot captured.'
reprolines='\n'.join(f"- **{d['id']}** ({d['surface']}): {d['reproduction']} Oracle: `{d['oracle']}`. Candidate: `{d['candidate']}`." for d in M['defects'])
summary=("Exact central 4265dcae fails tool/activity-row oracle parity: all 14 fleet56 defects remain residual. "
"Every native GPUI tool-row lane implementation file is byte-identical to fleet56 71192adb, and exact 4265dcae mechanical predicates still show flattened nested rows, discarded nested identity, missing hover chevron/running shimmer, whole-row error coloring, mutable expansion keys, absent oracle process/activity composition, no inner disclosure reset, explicit-null/nonzero terminal mishandling, missing single-file/Auto Review suppression, and input-starved ask rows. "
"The post-fleet56 Web/tool-schema/session changes do not touch the GPUI row implementation; runtime interaction was blocked by lock contention, but exact-source evidence is conclusive.")
md=f"""# fleet57 tool-rows-residual validation evidence

## Scope and verdict

- Lane: `tool-rows-residual` — tool/activity rows collapse/expand, nested rows, timing/icons/errors, process rows, and ask-question row/bubble behavior versus the TypeScript/React oracle.
- Exact candidate validated: `{C}` (direct central `gpui-rust-rewrite`; subject `{M['static_checks']['candidate_subject']}`).
- Immediate prior baseline: fleet56 `{M['fleet56_baseline']['commit']}` at `{M['fleet56_baseline']['artifact']}`. It was used only as prior-candidate evidence; all decisive predicates below were regenerated against exact `{C}` with `git show`.
- TypeScript oracle HEAD: `{M['oracle_head']}`; oracle dirty: `{str(M['oracle_dirty']).lower()}`.
- Verdict: **fail**. `{M['defect_count']}` oracle-parity defects remain. No fleet56 defect revalidated as fixed. The only lane-watchlist file changed after fleet56 is a Web/browser failed-turn ordering tie-break, not the native GPUI tool-row implementation.
- Validation mode: evidence-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, extra worktrees, or deletion outside this artifact/temp scope.

## Why this is not copied from fleet56

`validate_static.py` read exact candidate content with `git show {C}:<path>` and regenerated line-numbered excerpts plus machine predicates at `{M['static_checks']['generated_at']}`. Oracle evidence was reread from clean oracle checkout `{M['oracle_head']}` and mechanically summarized in `static/oracle-feature-checks.json`.

The direct fleet56-to-candidate hash comparison is `static/fleet56-to-candidate-lane-hash-comparison.json`:

- `all_native_tool_row_lane_files_same`: `{M['fleet56_delta']['all_native_tool_row_lane_files_same']}`
- `native_tool_row_lane_files_changed`: `{M['fleet56_delta']['native_tool_row_lane_files_changed']}`
- only watchlist difference: `{M['fleet56_delta']['only_watchlist_difference']}`

Post-fleet56 central commits considered:

{postcommits}

Assessment: {M['fleet56_delta']['assessment']}

## Exact-candidate mechanical checks

Key values from `static/static-checks.json` and `static/exact-feature-checks.json`:

| check | exact 4265dcae value | meaning |
|---|---:|---|
| `production_render_chat_count` | `{M['static_checks']['production_render_chat_count']}` | production transcript does not call oracle-shaped `render_chat` |
| `production_render_chat_node_count` | `{M['static_checks']['production_render_chat_node_count']}` | production transcript does not call `render_chat_node` |
| `production_process_group_mentions` | `{M['static_checks']['production_process_group_mentions']}` | production `main.rs` does not compose process groups |
| `production_chat_projection_mentions` | `{M['static_checks']['production_chat_projection_mentions']}` | production `main.rs` does not use `ChatProjection` |
| `nested_children_flattened_recursive` | `{M['static_checks']['nested_children_flattened_recursive']}` | child calls are emitted recursively as sibling rows |
| `nested_geometry_only_padding` | `{M['static_checks']['nested_geometry_only_padding']}` | nesting is represented by `depth * 16px` left padding |
| `exact_tool_parent_none_count` | `{M['static_checks']['exact_tool_parent_none_count']}` | exact reconstruction drops parent identity twice |
| `exact_tool_subcalls_empty_count` | `{M['static_checks']['exact_tool_subcalls_empty_count']}` | exact reconstruction drops children twice |
| `generic_has_chevron_down_outline_in_tool_row` | `{M['static_checks']['generic_has_chevron_down_outline_in_tool_row']}` | no oracle collapsed-hover chevron preview |
| `generic_has_hover_in_tool_row` | `{M['static_checks']['generic_has_hover_in_tool_row']}` | no oracle hover transition in row chrome |
| `generic_header_colors_whole_row` | `{M['static_checks']['generic_header_colors_whole_row']}` | error/warning color hits the whole header |
| `tool_key_includes_seq` | `{M['static_checks']['tool_key_includes_seq']}` | expansion key includes mutable row sequence |
| `tool_seq_uses_result_or_call_time` | `{M['static_checks']['tool_seq_uses_result_or_call_time']}` | sequence changes when result arrives |
| `turn_error_disclosure_removed` | `{M['static_checks']['turn_error_disclosure_removed']}` | stopped/error turn rows remove disclosure rather than always-open disabled chrome |
| `turn_control_has_no_has_content_gate_in_production` | `{M['static_checks']['turn_control_has_no_has_content_gate_in_production']}` | no oracle `hasContent` gate |
| `completed_process_groups_bash_only` | `{M['static_checks']['completed_process_groups_bash_only']}` | completed-turn grouping is only consecutive bash |
| `completed_process_ignores_step_grouping_settings` | `{M['static_checks']['completed_process_ignores_step_grouping_settings']}` | oracle step grouping settings are not honored |
| `terminal_null_exit_flattened_to_success` | `{M['static_checks']['terminal_null_exit_flattened_to_success']}` | explicit `[exit code: null]` is flattened to success |
| `assembly_single_file_body_suppression_absent` | `{M['static_checks']['assembly_single_file_body_suppression_absent']}` | no single-file raw-args suppression |
| `assembly_auto_review_fallback_absent` | `{M['static_checks']['assembly_auto_review_fallback_absent']}` | no Auto Review denial fallback/copy |
| `assembly_terminal_failure_promotion_absent` | `{M['static_checks']['assembly_terminal_failure_promotion_absent']}` | nonzero/signal terminal result is not promoted to row error state |
| `tool_row_has_running_text_shimmer` | `{M['static_checks']['tool_row_has_running_text_shimmer']}` | running row title/summary are static |
| `ask_result_model_used` | `{M['feature_checks']['ask_result_model_used']}` | specialized ask model remains partially wired |
| `ask_inputs_default_only` | `{M['feature_checks']['ask_inputs_default_only']}` | projection/inbox facts are always default false/None |
| `ask_action_not_copied` | `{M['feature_checks']['ask_action_not_copied']}` | reopen/review/disabled-review actions are dropped |
| `ask_panel_action_not_rendered` | `{M['feature_checks']['ask_panel_action_not_rendered']}` | native tool rows pass `panel: None` |
| `question_reply_copy_feedback_wired` | `{M['feature_checks']['question_reply_copy_feedback_wired']}` | positive bubble copy-feedback wiring remains present |

Settings-mode keys remain persistence/synchronization only: `transcriptView` count `{M['static_checks']['transcript_view_mentions_in_main']}`, `collapseTiming` count `{M['static_checks']['collapse_timing_mentions_in_main']}`, `foldedReplies` count `{M['static_checks']['folded_replies_mentions_in_main']}`. Exact grep evidence is `static/production-integration-grep.txt` and `static/production-process-composition-grep.txt` (zero production matches).

## Binary freshness and runtime serialization

- Manifest: `/Users/devin/dsh-fleet57-runtime/build-manifest.json`; candidate `{B.get('manifest_candidate_commit')}`; candidate match `{B.get('candidate_commit_matches')}`; build exit `{B.get('build_exit')}`; manifest built at `{B.get('manifest_built_at')}`.
- Canonical runtime binary verified: `/Users/devin/dsh-fleet57-runtime/dsh-gpui`; sha256 `{B.get('runtime_copy',{}).get('sha256')}`; size `{B.get('runtime_copy',{}).get('size_bytes')}`; sha/size/mtime match manifest: `{B.get('runtime_copy',{}).get('sha256_matches')}`/`{B.get('runtime_copy',{}).get('size_matches')}`/`{B.get('runtime_copy',{}).get('mtime_matches_manifest')}`; mtime `{B.get('runtime_copy',{}).get('mtime_utc')}`.
- Target binary sha/size also matched (`{B.get('target',{}).get('sha256_matches')}`/`{B.get('target',{}).get('size_matches')}`), with target mtime `{B.get('target',{}).get('mtime_utc')}` recorded transparently in `logs/binary-verification.json`.
- Binary verification time: `{B.get('verified_at')}`. Runtime-attempt binary verification: `{verified.get('verified_at','not reached')}`.
- Runtime status: `{runtime.get('status')}`. Lock waits observed: `{len(waits)}` (owners are in `logs/runtime-actions.jsonl`; no lock was stolen).
- Lock acquired: `{lockacq.get('utc','not reached')}`; owner `{lockacq.get('owner','not reached').replace(chr(10),' / ')}`.
- Launch: `{launch.get('launched_at','not reached')}`, pid `{launch.get('pid','n/a')}`, binary `{launch.get('binary','n/a')}`; binary built at `{launch.get('binary_built_at',B.get('manifest_built_at'))}`.
- Backend Ready observed: `{ready.get('observed_at','not reached')}`; ready `{ready.get('ready','n/a')}`.
- Process tree finished: `{fin.get('finished_at','not reached')}`, exit `{fin.get('exit','n/a')}`; lock released `{lockrel.get('utc','not reached')}`.
- Screenshots:
{shotlines}
- Runtime interpretation: screenshots/clicks are corroborative only. Even a fully hydrated screenshot cannot overturn exact production-source facts such as zero `render_chat`/process-group integration, mutable expansion keys, discarded nested identity, absent hover preview, absent running shimmer, or assembly regressions.

## Defect matrix summary

Full reproduction steps, oracle references, exact candidate references, and machine-readable evidence links are in `pass-fail-matrix.json`.

| id | severity | fleet45/fleet56 classification | surface | exact-candidate finding |
|---|---:|---|---|---|
{rows}

## Reproduction-index

{reprolines}

## Passes / fixed-or-unchanged surfaces

{passlines}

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
- `static/oracle-feature-checks.json` — machine-readable oracle predicates.

## Artifact inventory

- `result.json` — lane machine-readable final result.
- `pass-fail-matrix.json` — machine-readable defect/pass matrix with reproduction steps and exact oracle/candidate file-line references.
- `static/static-checks.json`, `static/exact-feature-checks.json`, `static/oracle-feature-checks.json` — exact-commit mechanical predicates.
- `static/*.txt` — line-numbered exact candidate and oracle excerpts.
- `static/fleet56-to-candidate-lane-hash-comparison.json`, `static/fleet56-to-candidate-*.diff` — direct prior-candidate delta evidence.
- `logs/binary-verification.json`, `logs/runtime-summary.json`, `logs/runtime-actions.jsonl` — freshness/serialization evidence.
- `build-manifest-copy.json` — small manifest copy.
- `commands.txt` — principal exact commands.
- `validate_static.py`, `build_matrix.py`, `finalize_report.py`, `scripts/` — small reproducibility scripts only.

## Bottom line

{summary}
"""
(A/'evidence.md').write_text(md)
res={
 'lane':'tool-rows-residual',
 'status':'fail',
 'summary':summary,
 'artifact_dir':str(A),
 'defect_count':M['defect_count'],
 'central_commit':C,
 'binary_built_at':B.get('manifest_built_at',''),
 'oracle_head':M['oracle_head'],
 'pass_fail_matrix':'pass-fail-matrix.json',
 'evidence':'evidence.md',
 'runtime_status':runtime.get('status'),
 'generated_at':utc(),
}
(A/'result.json').write_text(json.dumps(res,indent=2,sort_keys=True)+'\n')
print(json.dumps(res,indent=2))
