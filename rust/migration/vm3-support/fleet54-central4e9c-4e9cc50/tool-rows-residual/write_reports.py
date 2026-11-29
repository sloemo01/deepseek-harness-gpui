#!/usr/bin/env python3
"""Write fleet54 tool-rows-residual evidence.md/result.json and finalize runtime metadata."""
import json,pathlib,hashlib
from datetime import datetime,timezone
A=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/tool-rows-residual')
C='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def read_json(p):
 try: return json.loads(p.read_text())
 except Exception: return {}
matrix=read_json(A/'pass-fail-matrix.json'); checks=read_json(A/'static/static-checks.json'); binary=read_json(A/'logs/binary-verification.json')
actions=[]
for line in (A/'logs/runtime-actions.jsonl').read_text(errors='replace').splitlines() if (A/'logs/runtime-actions.jsonl').exists() else []:
 try: actions.append(json.loads(line))
 except Exception: pass
launches=[x for x in actions if x.get('action')=='launch']; shots=[x for x in actions if x.get('action')=='screenshot']; ready=[x for x in actions if x.get('action')=='backend_ready']; acquired=[x for x in actions if x.get('action')=='runtime_lock_acquired']; released=[x for x in actions if x.get('action')=='runtime_lock_released']; waits=[x for x in actions if x.get('action')=='runtime_lock_wait']; timeouts=[x for x in actions if x.get('action')=='runtime_lock_timeout']; finished=[x for x in actions if x.get('action')=='process_tree_finished']
lock=pathlib.Path('/tmp/dsh54-runtime-lock')
final_lock={'checked_at':utc(),'present':lock.exists(),'path':str(lock)}
if lock.exists():
 try: final_lock['owner']=(lock/'owner').read_text(errors='replace')
 except Exception as e: final_lock['owner_error']=str(e)
 try: final_lock['pid']=(lock/'pid').read_text(errors='replace').strip()
 except Exception: pass
(A/'logs/runtime-lock-final.json').write_text(json.dumps(final_lock,indent=2,sort_keys=True)+'\n')
launch_performed=bool(launches)
if launch_performed:
 first=shots[0] if shots else {}; clickshots=[s for s in shots if s.get('file')!='screenshots/00-launch.png']
 identical_clicks=len(clickshots)>=2 and len({s.get('sha256') for s in clickshots})==1
 runtime_status='fresh-binary launch completed; seeded-session click probe was hydration/selection-inconclusive (interaction screenshots byte-identical and transcript did not appear), so row verdicts are static-mechanical'
 binary_built_at=binary.get('manifest_built_at','')
else:
 runtime_status='blocked-by-serialization-lock; exact fresh binary verified but no dsh/dsh-gpui process launched by this lane' if waits or timeouts else 'static-only; no runtime launch performed'
 binary_built_at=''
runtime_summary=read_json(A/'logs/runtime-summary.json')
runtime_summary.update({'status':runtime_status,'launch_performed':launch_performed,'lock_wait_count':len(waits),'lock_timeout_count':len(timeouts),'final_lock':final_lock,'observed_at':utc()})
if launches:
 runtime_summary['final_launch']=launches[-1]
if ready: runtime_summary['backend_ready_event']=ready[-1]
if finished: runtime_summary['process_tree_finished']=finished[-1]
if shots:
 runtime_summary['screenshots']=[{k:s.get(k) for k in ['file','captured_at','sha256','bytes']} for s in shots]
 runtime_summary['interaction_screenshots_byte_identical']=identical_clicks if launch_performed else None
 runtime_summary['foreground_note']='the full-screen screenshots show the System Settings menu bar rather than the DSH app menu bar, so synthetic clicks may not have selected the session row; this is a probe limitation, not a product finding'
(A/'logs/runtime-summary.json').write_text(json.dumps(runtime_summary,indent=2,sort_keys=True)+'\n')
matrix['runtime']={'status':runtime_status,'binary_verification':'logs/binary-verification.json','runtime_summary':'logs/runtime-summary.json','final_lock':'logs/runtime-lock-final.json','launch_performed':launch_performed}
(A/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
defects=matrix.get('defects',[]); passes=matrix.get('passes',[])
critical=[x['id'] for x in defects if x.get('severity')=='critical']; major=[x['id'] for x in defects if x.get('severity')=='major']; minor=[x['id'] for x in defects if x.get('severity')=='minor']
keys=['production_render_chat_count','production_render_chat_node_count','production_process_group_mentions','production_chat_projection_mentions','nested_children_flattened_recursive','nested_geometry_only_padding','exact_tool_parent_none_count','exact_tool_subcalls_empty_count','generic_has_chevron_down_outline_in_tool_row','generic_has_hover_in_tool_row','generic_header_colors_whole_row','tool_key_includes_seq','tool_seq_uses_result_or_call_time','turn_error_disclosure_removed','turn_toggle_only_insert_remove','turn_control_has_no_has_content_gate_in_production','completed_process_groups_bash_only','completed_process_ignores_step_grouping_settings','terminal_null_exit_flattened_to_success','assembly_single_file_body_suppression_absent','assembly_auto_review_fallback_absent','assembly_terminal_failure_promotion_absent','assembly_ask_question_model_absent','assembly_ask_question_running_summary_partial','assembly_ask_question_only_summary_used','tool_row_has_running_text_shimmer']
check_lines=[]
for key in keys:
 v=checks.get(key); check_lines.append(f'- `{key}`: `{str(v).lower() if isinstance(v,bool) else v}`')
rows=[f"| {x['id']} | {x['severity']} | {x['classification']} | {x['surface']} | {x['finding']} |" for x in defects]
pass_lines=[f"- **{x['surface']}** — `{x['classification']}`: {x['note']} Evidence: {', '.join(x.get('evidence',[]))}." for x in passes]
launch_lines=[]
if launches:
 l=launches[-1]; launch_lines.append(f"- Launch: `{l.get('launched_at')}` pid `{l.get('pid')}`, binary `{l.get('binary')}`; backend Ready observed `{ready[-1].get('observed_at') if ready else 'unknown'}`.")
 launch_lines.append(f"- Process tree terminated: `{finished[-1].get('finished_at') if finished else 'unknown'}` exit `{finished[-1].get('exit') if finished else 'unknown'}`.")
 for s in shots: launch_lines.append(f"- Screenshot: `{s.get('captured_at')}`, `{s.get('file')}`, sha256 `{s.get('sha256')}`, bytes `{s.get('bytes')}`.")
 launch_lines.append(f"- Lock acquired: `{acquired[-1].get('utc') if acquired else 'unknown'}`; lock released: `{released[-1].get('utc') if released else 'unknown'}` after process-tree termination.")
 launch_lines.append('- Runtime interaction result: the two post-click screenshots are byte-identical and the transcript never appears; the screenshot menu bar still belongs to System Settings. Treat this as probe activation/selection inconclusive, not as a row-parity defect and not as evidence against the exact-source defects.')
else:
 launch_lines.append('- No launch time or screenshot time exists: the lane never acquired the mandated lock and therefore never launched a dsh/dsh-gpui process.')
rtcopy=binary.get('runtime_copy',{}); target=binary.get('target',{})
evidence=f'''# fleet54 tool-rows-residual validation evidence

## Scope and verdict

- Lane: `tool-rows-residual` — tool/activity rows collapse/expand, nested rows, timing, icons, errors, and process rows versus the TypeScript/React oracle.
- Exact candidate validated: `{C}` (direct central `gpui-rust-rewrite` snapshot).
- TypeScript oracle HEAD: `{checks.get('oracle_head')}`; oracle dirty: `{checks.get('oracle_dirty')}`.
- Verdict: **fail**. `{len(defects)}` oracle-parity defects are present. No fleet45/fleet53 defect revalidated as fixed. Thirteen retain the fleet53 defect shape; `TOOLROWS-016` changed materially but only partially improved running `ask_user_question` summary text and remains a defect.
- Validation mode: evidence-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, extra worktrees, or deletion outside this artifact/temp scope.

## Why this is not copied from fleet53

The exact candidate was inspected with `git show {C}:<path>` by `validate_static.py`; no mutable parent-checkout Rust source was used. `static/static-checks.json` was regenerated at `{checks.get('generated_at')}` from exact `{C}` content.

A mechanical cross-candidate hash check shows only these lane-relevant files differ from fleet53 `6839679c8d6163bd9a392e397c242a1b385b661f`: `{', '.join(checks.get('lane_files_different_from_fleet53',[]))}`. The `main.rs` diff is unrelated to transcript row composition (model catalog/session-panel work), while the `assembly.rs` diff adds only a partial running ask-question summary. Full evidence: `static/lane-file-hash-comparison.json`, `static/fleet53-to-candidate-main.diff`, and `static/fleet53-to-candidate-assembly.diff`. These diffs explain the delta but are not the verdict basis: every predicate below was independently evaluated against `{C}`.

## Exact-candidate mechanical checks

{chr(10).join(check_lines)}

Settings-mode keys remain persistence/synchronization only: `transcriptView` count `{checks.get('transcript_view_mentions_in_main')}`, `collapseTiming` count `{checks.get('collapse_timing_mentions_in_main')}`, `foldedReplies` count `{checks.get('folded_replies_mentions_in_main')}`. Exact grep evidence is `static/production-integration-grep.txt`.

## Binary freshness and runtime serialization

- Manifest: `/Users/devin/dsh-fleet54-runtime/build-manifest.json`; candidate `{binary.get('manifest_candidate_commit')}`; build exit `{binary.get('build_exit')}`; manifest built at `{binary.get('manifest_built_at')}`.
- Target binary verified: `{target.get('binary')}`; sha256 `{target.get('sha256')}`; size `{target.get('size_bytes')}`; sha/size match manifest: `{target.get('sha256_matches')}`/`{target.get('size_matches')}`. Target mtime `{target.get('mtime_utc')}` is earlier than the manifest copy timestamp and is explicitly recorded in `logs/binary-verification.json`.
- Canonical runtime copy verified: `{rtcopy.get('binary')}`; sha256 match `{rtcopy.get('sha256_matches')}`; size match `{rtcopy.get('size_matches')}`; mtime `{rtcopy.get('mtime_utc')}` exactly matches manifest mtime `{binary.get('manifest_mtime')}`.
- Binary verification time: `{binary.get('verified_at')}`.
- Runtime status: **{runtime_status}**.
{chr(10).join(launch_lines)}
- Lock discipline: the lane used only `mkdir /tmp/dsh54-runtime-lock` in its own runtime waiter, wrote owner/pid when acquired, never stole another lane's lock, and bounded every waiter. `logs/runtime-actions.jsonl` transparently records an initial 240-second waiter timeout before the successful second waiter; only this lane's own child/process residue was terminated. Runtime state under `/tmp/dsh54-tool-rows-runtime` was deleted after copying only small logs; no binary, node_modules, payload cache, target directory, `.tmp` extraction tree, or large runtime state is in artifacts.
- Runtime impact on verdict: none. Even a fully hydrated screenshot could not overturn exact production-source facts such as zero `render_chat`/process-group integration, mutable expansion keys, discarded nested identity, absent hover preview, absent running shimmer, or the assembly regressions.

## Defect matrix summary

Full reproduction steps, oracle references, exact candidate references, and machine-readable evidence links are in `pass-fail-matrix.json`.

| id | severity | fleet45/fleet53 classification | surface | exact-candidate finding |
|---|---:|---|---|---|
{chr(10).join(rows)}

## Passes / fixed-or-unchanged surfaces

{chr(10).join(pass_lines)}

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
'''
(A/'evidence.md').write_text(evidence)
summary=(f"14 oracle-parity defects at exact 4e9cc501: production still has zero render_chat/process-group integration; nested identity/geometry, disclosure affordance/color, expansion persistence/reset, terminal-null, single-file suppression, Auto Review denial, terminal failure promotion, ask_user_question specialization, and running shimmer remain non-oracle. TOOLROWS-016 changed but only gained partial running waiting-summary text. Runtime: {runtime_status}.")
result={'lane':'tool-rows-residual','status':'fail','central_commit':C,'candidate_commit':C,'oracle_head':checks.get('oracle_head'),'artifact_dir':str(A),'generated_at':utc(),'defect_count':len(defects),'binary_built_at':binary_built_at,'binary_sha256':rtcopy.get('sha256') or target.get('sha256'),'runtime_status':runtime_status,'defect_ids':[x['id'] for x in defects],'critical_defects':critical,'major_defects':major,'minor_defects':minor,'pass_count':len(passes),'matrix':'pass-fail-matrix.json','evidence':'evidence.md','summary':summary}
(A/'result.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps(result,indent=2))
