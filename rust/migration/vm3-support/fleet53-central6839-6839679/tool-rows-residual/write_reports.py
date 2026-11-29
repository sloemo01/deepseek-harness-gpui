#!/usr/bin/env python3
"""Write fleet53 tool-rows-residual evidence.md and result.json from validated artifacts."""
import json, pathlib, os
from datetime import datetime, timezone
A=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/tool-rows-residual')
C='6839679c8d6163bd9a392e397c242a1b385b661f'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def read_json(p):
    try: return json.loads(p.read_text())
    except Exception: return {}
matrix=read_json(A/'pass-fail-matrix.json')
checks=read_json(A/'static/static-checks.json')
binary=read_json(A/'logs/binary-verification.json')
runtime_summary=read_json(A/'logs/runtime-summary.json')
actions=[]
ap=A/'logs/runtime-actions.jsonl'
if ap.exists():
    for line in ap.read_text(errors='replace').splitlines():
        try: actions.append(json.loads(line))
        except Exception: pass
launches=[x for x in actions if x.get('action')=='launch']
shots=[x for x in actions if x.get('action')=='screenshot']
lock_acquired=[x for x in actions if x.get('action')=='runtime_lock_acquired']
lock_released=[x for x in actions if x.get('action')=='runtime_lock_released']
lock_timeout=[x for x in actions if x.get('action')=='runtime_lock_timeout']
lock_waits=[x for x in actions if x.get('action')=='runtime_lock_wait']
launch_performed=bool(launches)
if launch_performed:
    runtime_status='fresh-binary launch and seeded-session click probe completed; screenshots document hydration outcome, while row verdicts remain static-mechanical'
    binary_built_at=binary.get('manifest_built_at','')
else:
    if lock_timeout or lock_waits:
        runtime_status='blocked-by-serialization-lock; exact fresh binary verified but no dsh/dsh-gpui process launched by this lane'
    else:
        runtime_status='static-only; no runtime launch performed'
    binary_built_at=''
# owners seen, compacted in order
owners=[]
for x in lock_waits:
    owner=(x.get('existing') or '').split('\n')[0].replace('lane=','')
    if owner and owner not in owners: owners.append(owner)
lock=(pathlib.Path('/tmp/dsh53-runtime-lock'))
final_lock={'checked_at':utc(),'present':lock.exists(),'path':str(lock)}
if lock.exists():
    try: final_lock['owner']=(lock/'owner').read_text(errors='replace')
    except Exception as e: final_lock['owner_error']=str(e)
    try: final_lock['pid']=(lock/'pid').read_text(errors='replace').strip()
    except Exception: pass
(A/'logs/runtime-lock-final.json').write_text(json.dumps(final_lock,indent=2,sort_keys=True)+'\n')
# machine runtime summary when the smoke never launched
if not runtime_summary:
    runtime_summary={
      'status':runtime_status,
      'binary_built_at_manifest':binary.get('manifest_built_at'),
      'binary_sha256':binary.get('sha256'),
      'binary_sha256_matches':binary.get('sha256_matches'),
      'launch_performed':False,
      'lock_wait_count':len(lock_waits),
      'lock_owners_seen':owners,
      'lock_timeout':bool(lock_timeout),
      'final_lock':final_lock,
      'observed_at':utc(),
    }
else:
    runtime_summary['status']=runtime_status
    runtime_summary['final_lock']=final_lock
(A/'logs/runtime-summary.json').write_text(json.dumps(runtime_summary,indent=2,sort_keys=True)+'\n')
# update matrix runtime now that wait/launch resolved
matrix['runtime']={'status':runtime_status,'binary_verification':'logs/binary-verification.json','runtime_summary':'logs/runtime-summary.json','final_lock':'logs/runtime-lock-final.json','launch_performed':launch_performed}
(A/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
defects=matrix.get('defects',[])
passes=matrix.get('passes',[])
critical=[x['id'] for x in defects if x.get('severity')=='critical']
major=[x['id'] for x in defects if x.get('severity')=='major']
minor=[x['id'] for x in defects if x.get('severity')=='minor']
check_lines=[]
for key in [
 'production_render_chat_count','production_render_chat_node_count','production_process_group_mentions','production_chat_projection_mentions',
 'nested_children_flattened_recursive','nested_geometry_only_padding','exact_tool_parent_none_count','exact_tool_subcalls_empty_count',
 'generic_has_chevron_down_outline_in_tool_row','generic_has_hover_in_tool_row','generic_header_colors_whole_row',
 'tool_key_includes_seq','tool_seq_uses_result_or_call_time','turn_error_disclosure_removed','turn_toggle_only_insert_remove','turn_control_has_no_has_content_gate_in_production',
 'completed_process_groups_bash_only','completed_process_ignores_step_grouping_settings','terminal_null_exit_flattened_to_success',
 'assembly_single_file_body_suppression_absent','assembly_auto_review_fallback_absent','assembly_terminal_failure_promotion_absent','assembly_ask_question_absent','tool_row_has_running_text_shimmer'
]: check_lines.append(f'- `{key}`: `{str(checks.get(key)).lower() if isinstance(checks.get(key),bool) else checks.get(key)}`')
rows=[]
for x in defects:
    rows.append(f"| {x['id']} | {x['severity']} | {x['classification']} | {x['surface']} | {x['finding']} |")
pass_lines=[]
for x in passes:
    pass_lines.append(f"- **{x['surface']}** — `{x['classification']}`: {x['note']} Evidence: {', '.join(x.get('evidence',[]))}.")
launch_lines=[]
if launch_performed:
    l=launches[-1]
    launch_lines.append(f"- Launch: `{l.get('launched_at')}` pid `{l.get('pid')}`, binary `{l.get('binary')}`.")
    if shots:
        for s in shots:
            launch_lines.append(f"- Screenshot: `{s.get('captured_at')}`, `{s.get('file')}`, sha256 `{s.get('sha256')}`, bytes `{s.get('bytes')}`.")
    if lock_acquired: launch_lines.append(f"- Lock acquired: `{lock_acquired[-1].get('utc')}`.")
    if lock_released: launch_lines.append(f"- Lock released: `{lock_released[-1].get('utc')}` after process-tree termination.")
else:
    launch_lines.append('- No launch time or screenshot time exists: the lane never acquired the mandated lock and therefore never launched a dsh/dsh-gpui process.')
    launch_lines.append(f"- Lock waits recorded: `{len(lock_waits)}`; owners observed included: {', '.join(owners[:8]) or 'none'}.")
    owner_line = final_lock.get('owner', '').splitlines()[0] if final_lock.get('owner') else 'unknown'
    launch_lines.append(f"- Final lock state at `{final_lock['checked_at']}`: present=`{final_lock['present']}`, owner `{owner_line}`.")
rtcopy=binary.get('runtime_copy',{})
evidence=f'''# fleet53 tool-rows-residual validation evidence

## Scope and verdict

- Lane: `tool-rows-residual` — tool/activity rows collapse/expand, nested rows, timing, icons, errors, and process rows versus the TypeScript/React oracle.
- Exact candidate validated: `{C}` (direct central `gpui-rust-rewrite` snapshot).
- TypeScript oracle HEAD: `{checks.get('oracle_head')}`; oracle dirty: `{checks.get('oracle_dirty')}`.
- Verdict: **fail**. `{len(defects)}` oracle-parity defects are present: all 9 fleet45 row defects remain residual or changed-but-not-fixed, and 5 post-fleet45 regressions remain in the exact candidate. No fleet45 defect revalidated as fixed.
- Validation mode: evidence-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, extra worktrees, or deletion outside this artifact/temp scope.

## Why this is not copied from older fleets

The exact candidate was inspected with `git show {C}:<path>` by `extract_validate.py`; no mutable parent-checkout Rust source was used. `static/static-checks.json` was regenerated at `{checks.get('generated_at')}` from exact `{C}` content.

A cross-candidate hash check shows every lane-relevant production file is byte-identical to fleet52 `c9ff5b7565c004d124b2c523119c712b01256938` (`static/lane-file-hash-comparison.json`; `static/fleet52-to-candidate-lane-diff.txt` is empty). That explains why the fleet52 defect shape is unchanged, but it is not the basis of the verdict: each predicate below was independently evaluated against `{C}`. A fleet45-to-candidate assembly/render diff is retained as `static/fleet45-to-candidate-assembly-render.diff` to show the post-fleet45 regressions directly.

## Exact-candidate mechanical checks

{chr(10).join(check_lines)}

Settings-mode keys remain persistence/synchronization only: `transcriptView` count `{checks.get('transcript_view_mentions_in_main')}`, `collapseTiming` count `{checks.get('collapse_timing_mentions_in_main')}`, `foldedReplies` count `{checks.get('folded_replies_mentions_in_main')}`. Exact grep evidence is `static/production-integration-grep.txt`.

## Binary freshness and runtime serialization

- Manifest: `/Users/devin/dsh-fleet53-runtime/build-manifest.json`; candidate `{binary.get('manifest_candidate_commit')}`; build exit `{binary.get('build_exit')}`; manifest built at `{binary.get('manifest_built_at')}`.
- Target binary verified: `{binary.get('binary')}`; sha256 `{binary.get('sha256')}`; size `{binary.get('size_bytes')}`; sha/size match manifest: `{binary.get('sha256_matches')}`/`{binary.get('size_matches')}`. Target mtime `{binary.get('binary_mtime_utc')}` is earlier than the manifest copy timestamp and is explicitly recorded in `logs/binary-verification.json`.
- Canonical runtime copy verified: `{rtcopy.get('binary')}`; sha256 match `{rtcopy.get('sha256_matches')}`; size match `{rtcopy.get('size_matches')}`; mtime `{rtcopy.get('mtime_utc')}` exactly matches manifest mtime `{binary.get('manifest_mtime')}`.
- Binary verification time: `{binary.get('verified_at')}`.
- Runtime status: **{runtime_status}**.
{chr(10).join(launch_lines)}
- Lock discipline: the lane used only `mkdir /tmp/dsh53-runtime-lock` in its own runtime waiter, wrote owner/pid when acquired, never stole another lane's lock, and its waiter was bounded. Runtime state under `/tmp/dsh53-tool-rows-runtime` is deleted by the smoke script after copying only small logs; no binary, node_modules, payload cache, target directory, `.tmp` extraction tree, or large runtime state is in artifacts.
- Runtime impact on verdict: none. Even a successful smoke screenshot could not overturn exact production-source facts such as zero `render_chat`/process-group integration, mutable expansion keys, discarded nested identity, absent hover preview, absent running shimmer, or the assembly regressions.

## Defect matrix summary

Full reproduction steps, oracle references, exact candidate references, and machine-readable evidence links are in `pass-fail-matrix.json`.

| id | severity | fleet45 classification | surface | exact-candidate finding |
|---|---:|---|---|---|
{chr(10).join(rows)}

## Passes / fixed-or-unchanged surfaces

{chr(10).join(pass_lines)}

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
'''
(A/'evidence.md').write_text(evidence)
summary=(f"{len(defects)} oracle-parity defects at exact 6839679c: all 9 fleet45 tool/activity-row defects remain residual/changed-not-fixed, and 5 post-fleet45 regressions affect single-file raw input, Auto Review denial, terminal row error state, ask_user_question rows, and running shimmer. Production still has zero render_chat/process-group integration. Runtime: {runtime_status}.")
result={
 'lane':'tool-rows-residual',
 'status':'fail',
 'central_commit':C,
 'candidate_commit':C,
 'oracle_head':checks.get('oracle_head'),
 'artifact_dir':str(A),
 'generated_at':utc(),
 'defect_count':len(defects),
 'binary_built_at':binary_built_at,
 'binary_sha256':binary.get('sha256'),
 'runtime_status':runtime_status,
 'defect_ids':[x['id'] for x in defects],
 'critical_defects':critical,
 'major_defects':major,
 'minor_defects':minor,
 'pass_count':len(passes),
 'matrix':'pass-fail-matrix.json',
 'evidence':'evidence.md',
 'summary':summary,
}
(A/'result.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps(result,indent=2))
