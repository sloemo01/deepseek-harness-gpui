#!/usr/bin/env python3
"""Write fleet56 evidence.md and result.json from matrix/runtime artifacts."""
import json, pathlib
from datetime import datetime, timezone
A=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/tool-rows-residual')
M=json.loads((A/'pass-fail-matrix.json').read_text())
B=json.loads((A/'logs/binary-verification.json').read_text())
C=M['central_commit']
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
runtime=M.get('runtime',{})
actions=[]
ap=A/'logs/runtime-actions.jsonl'
if ap.exists():
 actions=[json.loads(l) for l in ap.read_text().splitlines() if l.strip()]
shots=[a for a in actions if a.get('action')=='screenshot']
launch=next((a for a in actions if a.get('action')=='launch'),{})
ready=next((a for a in actions if a.get('action')=='backend_ready'),{})
lockacq=next((a for a in actions if a.get('action')=='runtime_lock_acquired'),{})
lockrel=next((a for a in actions if a.get('action')=='runtime_lock_released'),{})
fin=next((a for a in actions if a.get('action')=='process_tree_finished'),{})
waits=[a for a in actions if a.get('action')=='runtime_lock_wait']
shotlines='\n'.join(f"  - `{s['file']}` captured `{s['captured_at']}`, sha256 `{s['sha256']}`, bytes `{s['bytes']}`" for s in shots) or '  - No runtime screenshot captured.'
def row(d):
 me=', '.join(f'{k}={v}' for k,v in d['mechanical_evidence'].items())
 return f"| {d['id']} | {d['severity']} | {d['classification']} | {d['surface']} | {d['finding']} |"
rows='\n'.join(row(d) for d in M['defects'])
passlines='\n'.join(f"- **{p['surface']}** — `{p['classification']}`: {p['note']}" for p in M['passes'])
changed=', '.join(M['fleet55_delta']['changed_lane_files']) or 'none'
status='fail'
summary=f"Exact central {C[:8]} still fails tool/activity-row oracle parity: all 14 fleet55 defects remain residual; production still bypasses oracle process composition and tool rows keep the same nested/disclosure/expansion/error/terminal/ask/shimmer defects. Post-fleet55 forward motion is narrow positive chrome: Ask question-reply copy feedback is now wired and Think row disclosure/body rendering improved outside the counted tool-row defect set."
runtime_status=runtime.get('status','runtime-pending-or-unavailable')
md=f"""# fleet56 tool-rows-residual validation evidence

## Scope and verdict

- Lane: `tool-rows-residual` — tool/activity rows collapse/expand, nested rows, timing, icons, errors, process rows, and ask-question row/bubble behavior versus the TypeScript/React oracle.
- Exact candidate validated: `{C}` (direct central `gpui-rust-rewrite` snapshot; subject `{M['static_checks']['candidate_subject']}`).
- TypeScript oracle HEAD: `{M['oracle_head']}`; oracle dirty: `{str(M['oracle_dirty']).lower()}`.
- Verdict: **fail**. `{M['defect_count']}` oracle-parity defects remain. No fleet55 defect revalidated as fixed. The post-fleet55 Ask question-reply copy-feedback wiring is a positive new chrome sub-surface, and native Think row rendering improved, but neither closes any counted tool-row defect.
- Validation mode: evidence-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, extra worktrees, or deletion outside this artifact/temp scope.

## Why this is not copied from fleet55

The exact candidate was inspected with `git show {C}:<path>` by `validate_static.py`; no mutable parent-checkout Rust source was used. `static/static-checks.json` was regenerated at `{M['static_checks']['generated_at']}` from exact `{C[:8]}` content. Oracle evidence was read from the clean oracle checkout and mechanically summarized in `static/oracle-feature-checks.json`.

A mechanical cross-candidate hash check (`static/lane-file-hash-comparison.json`) shows these lane files changed since fleet55 `{M['fleet55_baseline']['commit']}`:

```
{changed}
```

The decisive files for the counted tool-row defects — `u127a/render.rs`, `u127a/cards.rs`, `u127a/assembly.rs`, `u127a/row.rs`, `u127a/ask.rs`, `u115a/view.rs`, `u116b/process_group.rs`, and `u126a/turn_process_view.rs` — are byte-identical to fleet55. The `main.rs`/`transcript.rs` delta is the QuestionReply copy-feedback interaction; `u116b/reasoning.rs` is the separate native Think row improvement. Exact grep/count evidence still shows zero production process-composition integration and the same u127a assembly/render mechanics. Every verdict below is independently based on exact `{C[:8]}` predicates, not fleet55 inheritance.

## Exact-candidate mechanical checks

Key values from `static/static-checks.json` and `static/exact-feature-checks.json`:

| check | exact {C[:8]} value | meaning |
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
| `question_reply_copy_feedback_wired` | `{M['feature_checks']['question_reply_copy_feedback_wired']}` | new positive bubble copy-feedback wiring |

Settings-mode keys remain persistence/synchronization only: `transcriptView` count `{M['static_checks']['transcript_view_mentions_in_main']}`, `collapseTiming` count `{M['static_checks']['collapse_timing_mentions_in_main']}`, `foldedReplies` count `{M['static_checks']['folded_replies_mentions_in_main']}`. Exact grep evidence is `static/production-integration-grep.txt`.

## Binary freshness and runtime serialization

- Manifest: `/Users/devin/dsh-fleet56-runtime/build-manifest.json`; candidate `{B.get('manifest_candidate_commit')}`; build exit `{B.get('build_exit')}`; manifest built at `{B.get('manifest_built_at')}`.
- Canonical runtime binary verified: `/Users/devin/dsh-fleet56-runtime/dsh-gpui`; sha256 `{B.get('runtime_copy',{}).get('sha256')}`; size `{B.get('runtime_copy',{}).get('size_bytes')}`; sha/size/mtime match manifest: `{B.get('runtime_copy',{}).get('sha256_matches')}`/`{B.get('runtime_copy',{}).get('size_matches')}`/`{B.get('runtime_copy',{}).get('mtime_matches_manifest')}`; mtime `{B.get('runtime_copy',{}).get('mtime_utc')}`.
- Target binary sha/size also matched (`{B.get('target',{}).get('sha256_matches')}`/`{B.get('target',{}).get('size_matches')}`), with target mtime `{B.get('target',{}).get('mtime_utc')}` recorded transparently in `logs/binary-verification.json`.
- Binary verification time: `{B.get('verified_at')}`. Runtime-attempt binary verification: `{next((a for a in reversed(actions) if a.get('action')=='binary_verified'),{}).get('verified_at','not reached')}`.
- Runtime status: `{runtime_status}`. Lock waits observed before abort/no-acquisition: `{len(waits)}` (owners are in `logs/runtime-actions.jsonl`; no lock was stolen).
- Lock acquired: `{lockacq.get('utc','not reached')}`; owner `{lockacq.get('owner','not reached').replace(chr(10),' / ')}`.
- Launch: `{launch.get('launched_at','not reached')}`, pid `{launch.get('pid','n/a')}`, binary `{launch.get('binary','n/a')}`; binary built at `{launch.get('binary_built_at',B.get('manifest_built_at'))}`.
- Backend Ready observed: `{ready.get('observed_at','not reached')}`; ready `{ready.get('ready','n/a')}`.
- Process tree finished: `{fin.get('finished_at','not reached')}`, exit `{fin.get('exit','n/a')}`; lock released `{lockrel.get('utc','not reached')}`.
- Screenshots:
{shotlines}
- Runtime interpretation: screenshots/clicks are corroborative. Even a fully hydrated screenshot cannot overturn exact production-source facts such as zero `render_chat`/process-group integration, mutable expansion keys, discarded nested identity, absent hover preview, absent running shimmer, or assembly regressions.

## Defect matrix summary

Full reproduction steps, oracle references, exact candidate references, and machine-readable evidence links are in `pass-fail-matrix.json`.

| id | severity | fleet45/fleet55 classification | surface | exact-candidate finding |
|---|---:|---|---|---|
{rows}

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

{summary}
"""
(A/'evidence.md').write_text(md)
result={
 'lane':'tool-rows-residual','status':status,'summary':summary,'artifact_dir':str(A),'defect_count':M['defect_count'],'central_commit':C,'binary_built_at':B.get('manifest_built_at',''),
 'generated_at':utc(),'runtime_status':runtime_status,'oracle_head':M['oracle_head'],'pass_fail_matrix':'pass-fail-matrix.json','evidence':'evidence.md'
}
if str(runtime_status).startswith(('blocked','static-only','runtime-pending')):
 result['binary_built_at']=''

(A/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps(result,indent=2,sort_keys=True))
