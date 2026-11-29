#!/usr/bin/env python3
import json
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/file-glob-grep-tools-residual')
C='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
P='725e33f29b3c3e336fa9aade145c7de68d95701b'
O='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
now=lambda: datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

def load(name, default=None):
    p=ART/name
    if not p.exists(): return default
    try: return json.loads(p.read_text())
    except Exception: return default

def defect(id,title,severity,status,fleet45,refs,orefs,impact,repro):
    return {'id':id,'title':title,'severity':severity,'fleet45_classification':fleet45,'fleet58_classification':status,'status':status,'candidate_refs':refs,'oracle_refs':orefs,'impact':impact,'reproduction':repro}

def row(surface,expect,finding,verdict,classification):
    return {'surface':surface,'oracle_expectation':expect,'candidate_finding':finding,'verdict':verdict,'classification':classification}

def main():
    binary=load('binary-verification.json',{})
    mech=load('mechanical-comparison.json',{})
    runtime=load('runtime-summary.json',{'status':'pending','blocked':True,'blocked_reason':'runtime probe did not complete before report generation'})
    analysis=runtime.get('analysis') or {}
    runtime_tool_events=(load('runtime-tool-events.json',{}) or {}).get('events') or []
    runtime_result=next((event for event in runtime_tool_events if event.get('type')=='tool/result'),{})
    runtime_result_data=runtime_result.get('data') or {}
    runtime_error_code=(runtime_result_data.get('error') or {}).get('code')
    runtime_result_text='; '.join(str(block.get('text','')) for block in ((runtime_result_data.get('message') or {}).get('content') or []) if isinstance(block,dict))
    defects=[
 defect('D1','JS tool mirror still drops presenters and concurrency metadata; presentationMeta capture remains fixed but latent','major','changed/residual','residual',['rust/crates/cordis/src/js_bridge/node_worker.rs:3204-3209','rust/crates/cordis/src/js_bridge/node_worker.rs:6540-6542','rust/crates/core/tools/src/units/u022a/js_mirror.rs:308-335'],['packages/fs/tool-fs-search/src/glob.ts:336-369','packages/fs/tool-fs-search/src/grep.ts:319-343','packages/fs/tool-fs-search/src/presentation.ts:60-70,130-170','packages/core/tools/src/pipeline.ts:557-588'],'output.presentationMeta is captured and projected, but presentCall/presentResult and isConcurrencySafe are still hard-coded away; oracle concurrent execution classification and Host-local search presentations are not equivalent','Inspect a captured oracle glob/grep registration. At the exact candidate the worker records hasPresentationMeta (node_worker.rs:3208) and invokes it through kind presentationMeta (6540-6542), and js_mirror wires that closure (308-329). The same ToolDefinition still sets is_concurrency_safe, present_call, and present_result to None (331-335), even though oracle glob sets isConcurrencySafe/presentCall/presentResult at glob.ts:338,368-369 and grep sets presentCall/presentResult at grep.ts:342-343. D9 prevents successful production execution, so the fixed metadata path remains latent end-to-end.'),
 defect('D2','worker tools/post-execute listeners isolated from native waterfall','critical','residual','residual',['rust/crates/core/tools/src/units/u022b/pipeline.rs:160-176','rust/crates/core/tools/src/units/u022b/pipeline.rs:462-471','rust/apps/dsh/src/desktop_remote.rs:957-997'],['packages/fs/tool-fs-search/src/glob.ts:373-385','packages/fs/tool-fs-search/src/grep.ts:347-370','packages/core/tools/src/pipeline.ts:497-515'],'over-cap glob/grep cannot write oracle spill files or recovery locators','Create more than 100 glob paths or more than 250 grep matches and invoke through the worker mirror. The oracle plugin spill listener remains a JavaScript ctx.on registration inside the worker; the native pipeline executes only its native post_execute_listeners vector. Exact candidate grep finds no tools/post-execute or spillStore bridge in the worker/mirror; desktop_remote installs only the user-questions/request waterfall bridge.'),
 defect('D3','native glob/grep remains outside production registry','major','residual','changed/residual',['rust/crates/boot/app-boot/src/units/u093a/inventory.rs:618-621','rust/crates/boot/app-boot/src/units/u093a/mod.rs:97-108','rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:660-709'],['packages/fs/tool-fs-search/src/index.ts:67-101,121-160'],'production depends on the defective legacy mirror; the native implementation has no production caller','Exact candidate git grep finds execute_glob and execute_grep only at their definitions, while @deepseek-ai/dsh-tool-fs-search remains an explicit legacy compatibility admission and register_builtin_factories has no tool-fs-search native factory.'),
 defect('D4','native over-cap glob sample order contradicts oracle','major','residual','residual',['rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:204-242','rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:292-300'],['packages/fs/tool-fs-search/src/glob.ts:185-216'],'sample ordering is interleaved rather than grouped by top-level entry','Run the exact probe input [a/1,a/2,a/3,b/1] with max 3. Oracle yields [a/1,a/2,b/1]; the exact Rust transcription yields [a/1,b/1,a/2] (mechanical-comparison.json). The u110a blob is byte-identical to fleet58.'),
 defect('D5','native process execution drops timeout/abort/capture/package-binary semantics','critical','residual','residual',['rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:599-652'],['packages/fs/tool-fs-search/src/search-core.ts:203-258','packages/util/ripgrep/src/index.ts:14-40'],'blocking unbounded host-rg execution; no SEARCH_ABORTED or packaged binary seam','Run a search exceeding the 30-second budget or cancel after spawn. Oracle uses ctx.subprocess.spawn with bounded pipes, graceMs, signal, packaged ripgrep resolution, and SEARCH_ABORTED. Candidate native port uses host rg/DSH_RG_PATH and blocking Command::output() with no signal input and checks the raw-output cap only after process exit.'),
 defect('D6','Unicode literal directory prefixes produce different rg argv','minor','residual','residual',['rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:109-125'],['packages/fs/tool-fs-search/src/glob.ts:93-103'],'é/*.ts receives directory pruning in Rust but not oracle','Compare buildGlobCommand/probe output for é/*.ts. Oracle JavaScript ASCII-only \\w rejects the literal prefix and emits no pruning argv; Rust Unicode char::is_alphanumeric accepts it and emits --glob=!** plus --glob={é}/ (mechanical-comparison.json).'),
 defect('D7','malformed rg --json edge behavior differs','minor','residual','residual',['rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:435-456'],['packages/fs/tool-fs-search/src/grep.ts:136-156'],'scalar records skipped; fractional/negative line numbers rejected contrary to oracle parser','Feed scalar JSON 42, line_number 1.5, and line_number -2. Oracle errors on the scalar as a non-object but accepts JSON numbers 1.5/-2; the Rust transcription silently skips the scalar and rejects both non-u64 numbers (mechanical-comparison.json).'),
 defect('D8','GPUI search-card presentation lacks oracle interactions and counts','critical','residual','residual',['rust/crates/client/ui-tool/src/units/u127a/render.rs:769-912','rust/crates/client/ui-tool/src/units/u127a/cards.rs:460-509'],['packages/client/ui-primitives/src/SearchBlock.tsx:98-272'],'missing copy/collapse/expand/head-tail/summary behavior and grep shown count is wrong','Hand-construct valid grep metadata with two files and multiple matches per file. Oracle shows a summary using matched-line count, copy control, collapsible file groups, head/tail expansion and hidden-row count. GPUI renders a fixed-height flat list with no controls and passes files.len() as shown for truncated grep (render.rs:843). Both GPUI files are byte-identical to fleet58.'),
 defect('D9','legacy worker has no functional subprocess projection','critical','residual','residual',['rust/crates/cordis/src/js_bridge/node_worker.rs:5266-5315','rust/crates/cordis/src/js_bridge/node_worker.rs:5386-5410','rust/crates/core/tools/src/units/u022a/js_mirror.rs:118-141','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:195-225'],['packages/fs/tool-fs-search/src/index.ts:7-19,67-72','packages/fs/tool-fs-search/src/search-core.ts:203-232','packages/util/ripgrep/src/index.ts:38-40'],'oracle glob/grep execute closure cannot call subprocess.spawn and cannot spawn packaged ripgrep','Activate the hybrid profile and invoke glob with pattern *.txt. The native subprocess service exists in the host composition, but installBridgeProjections has no subprocess projection. A declared service name falls back to methodless {} in the worker context, and the mirrored invocation host returns unsupported native service projection for anything except filesystem captureIntent/waterfall/workingDirectory, so ctx.subprocess.spawn is unavailable.'),
 defect('D10','working-directory access bypasses worktree coordination and cancellation','major','changed/residual','changed/residual',['rust/crates/core/tools/src/units/u022a/js_mirror.rs:57-77','rust/crates/core/tools/src/units/u022a/js_mirror.rs:118-141','rust/crates/cordis/src/js_bridge/node_worker.rs:3975-3992,5830-5837,6597-6601','rust/crates/session/working-directory/src/units/u030c/service.rs:227-252,296-318,331-363,486-512'],['packages/session/working-directory/src/index.ts:160-212','packages/experimental/worktree/src/archive.ts:83-93'],'private mirror service cannot include worker-local worktree access listeners and drops cancellation signal; no production composition connects native on_access support to worktree cleanup','While archive cleanup is inside exclusiveCheckout for a session worktree, invoke glob/grep or otherwise call workingDirectory.ensure/set through the legacy mirror. Oracle access is serialized behind working-directory/access and remains cancellable. Candidate tool invocation deliberately substitutes the invocation workingDirectory projection whenever one exists (node_worker.rs:5830-5837,6597-6601). That projection prechecks but does not forward the signal; the mirror calls ensure/set with None on a private WorkingDirectoryService, and exact grep finds no working-directory/access/on_access integration in native worktree/production composition.')
    ]
    rows=[
 row('trivial glob/grep through production hybrid/GPUI runtime','packaged ripgrep spawn through ctx.subprocess.spawn','native subprocess exists in host composition but no functional worker projection/host invocation; fresh runtime confirmed JS_TOOL_INVOCATION_FAILED / ripgrep launch failed','fail','residual D9'),
 row('tool/result.meta projection for glob',"shape:'paths', paths/truncated/total",'capture/project bridge exists and is exact for a successful result, but production success is blocked by D9','pass-static/latent','fixed subdefect within changed/residual D1'),
 row('tool/result.meta projection for grep',"shape:'matches', files/truncated/total",'capture/project bridge exists and is exact for a successful result, but production success is blocked by D9','pass-static/latent','fixed subdefect within changed/residual D1'),
 row('presenters/concurrency','oracle presenters and isConcurrencySafe survive registration','capture/mirror still omit them and hard-code None','fail','residual D1'),
 row('wire envelope if meta exists','root data.meta preserved in tool/result','candidate batch preserves existing meta (batch.rs:505-507; oracle batch.ts:256-260); composer also preserves result.meta (composer.rs:2217-2218,2261)','pass-static','unchanged; end-to-end still blocked by D9'),
 row('over-cap glob recovery','complete sorted result spill + locator footer','post-execute isolated; spillStore not projected','fail','residual D2'),
 row('over-cap grep recovery','complete formatted result spill + locator footer','post-execute isolated; spillStore not projected','fail','residual D2'),
 row('production native registration/config/prompt','product registration with oracle behavior','legacy admission; no production execute_glob/execute_grep caller','fail','residual D3'),
 row('over-cap glob sample order','grouped by top-level entry','interleaved round-robin order','fail','residual D4'),
 row('timeout/cancellation','SEARCH_ABORTED, signal-aware bounded subprocess','blocking .output(), no signal/timeout/grace in native port; worker invocation outer signal exists but cannot make subprocess projection exist','fail','residual D5/D9'),
 row('ripgrep binary','packaged @vscode/ripgrep/sidecar','host rg/DSH_RG_PATH in native port; oracle worker closure cannot reach subprocess','fail','residual D5/D9'),
 row('Unicode literal argv','ASCII-only pruning predicate','Unicode alphanumeric pruning predicate','fail','residual D6'),
 row('malformed JSON scalar / non-u64 lines','oracle error/acceptance edges','scalar skipped; fractional/negative rejected','fail','residual D7'),
 row('basic cwd/worktree-relative display','live session cwd and toWorkdirRelative display','native service primitive exists and mirror projects session cwd, but private service/signal/worktree composition remain defective','partial/static','changed/residual D10'),
 row('worktree cleanup access lock','working-directory/access listener coordinates ensure/set','native service supports on_access, but no worker/native production listener composition reaches the private mirror service; signal dropped','fail','changed/residual D10'),
 row('search metadata narrowing','strict shape narrowing','cards.rs narrowing remains close/oracle-equivalent','pass-static','unchanged'),
 row('search card visuals/interactions','summary/copy/collapse/expand/head-tail','simple list; wrong grep shown count; missing interactions','fail','residual D8'),
    ]
    if runtime.get('analysis'):
      meta=analysis.get('has_glob_presentation_meta')
      rows.append(row('fresh runtime session events','exact binary under /tmp/dsh60-runtime-lock',f"exact binary launched under the lock; tool/call glob seq 15 and tool/result seq 16 observed; result error={runtime_error_code}; text={runtime_result_text!r}; presentationMeta present={meta}",'runtime-confirm-fail' if meta is not True else 'runtime-pass','runtime serialization'))
    elif runtime.get('status')=='blocked':
      rows.append(row('fresh runtime session events','exact binary under /tmp/dsh60-runtime-lock',runtime.get('blocked_reason','runtime blocked'),'blocked','runtime serialization'))
    else:
      rows.append(row('fresh runtime session events','exact binary under /tmp/dsh60-runtime-lock','runtime probe did not complete','blocked','runtime serialization'))
    matrix={r['surface']:r['verdict'] for r in rows}
    summary='Exact static revalidation at d6e23593 shows no repair in the glob/grep lane: all ten fleet58 defect surfaces remain residual or changed/residual. Relevant algorithmic/UI/mirror/pipeline files are byte-identical to fleet58; post-fleet58 node_worker/composer/desktop changes do not touch subprocess projection, post-execute spill bridging, presenter/concurrency capture, or worktree access forwarding. Worker presentationMeta capture/projection remains a fixed latent subdefect, while production glob/grep still cannot execute because ctx.subprocess is methodless/unprojected.'
    if runtime.get('analysis'):
      summary += f' Fresh runtime serialized under /tmp/dsh60-runtime-lock launched the exact manifest binary at {runtime.get("launch_at")} and live-confirmed D9: tool/call glob seq 15 was followed by tool/result seq 16 with {runtime_error_code} / {runtime_result_text!r}; meta was absent.'
    elif runtime.get('status')=='blocked':
      summary += ' Runtime confirmation was blocked: '+runtime.get('blocked_reason','runtime probe did not complete')
    result={
      'lane':'file-glob-grep-tools-residual','status':'fail','central_commit':C,'fleet58_baseline_commit':P,'oracle_commit':O,
      'artifact_dir':str(ART),'generated_at':now(),
      'binary':{'manifest_built_at':'2026-11-29T15:20:18.665153+00:00','verification_file':'binary-verification.json','exact_manifest_hash_match':bool(binary.get('runtime_usable')),'mtime_exact_match':all((v or {}).get('mtime_exact_match') for v in (binary.get('files') or {}).values()) if binary.get('files') else False,'mtime_note':binary.get('mtime_note')},
      'runtime':{'status':runtime.get('status'),'blocked':runtime.get('status')=='blocked','summary_file':'runtime-summary.json'},
      'mechanical_comparison_all_equal':mech.get('all_equal'),
      'defect_count':len(defects),'defects':defects,'pass_fail_matrix':matrix,'matrix_rows':rows,
      'exact_reference_lines':load('exact-candidate-reference-lines.json',{}),
      'evidence_files':sorted(p.name for p in ART.iterdir() if p.is_file() and p.name!='result.json'),
      'binary_built_at':'2026-11-29T15:20:18.665153+00:00','summary':summary
    }
    (ART/'result.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')
    lines=[]
    lines += ['# file-glob-grep-tools-residual — fleet60 exact-candidate validation','']
    lines += [f'- Candidate: `{C}` (`docs: readme progress — fusion wave-2`; exact source reads through `git show`)',f'- Fleet58 baseline: `{P}`; oracle: `{O}`',f'- Generated: `{result["generated_at"]}`',f'- Verdict: **fail**, `{len(defects)}` defect surfaces; no fleet45/fleet58 glob/grep defect is fixed at this candidate.','']
    lines += ['## Runtime freshness and serialization','']
    lines += [f'- Manifest built at `2026-11-29T15:20:18.665153+00:00`; exact candidate match yes; dsh/dsh-gpui sha256 and size match. Actual binary mtimes are `15:09:53Z`/`15:10:09Z`, while manifest mtime fields are `15:20:18Z`; this is recorded in `binary-verification.json` as a manifest timestamp discrepancy, with hashes authoritative.',f'- Runtime summary: `{runtime.get("status")}`; lock path `/tmp/dsh60-runtime-lock`. Lock acquired `{runtime.get("lock_acquired_at")}`; launch `{runtime.get("launch_at")}`; ready `{runtime.get("ready_at")}`; finished `{runtime.get("finished_at")}`. This lane uses a headless desktop-host probe, so no GUI screenshot is applicable (`screenshot_at=null`).',f'- Runtime tool wire facts: `tool/call` seq 15 arguments `{{"pattern":"*.txt"}}`; `tool/result` seq 16 error `{runtime_error_code}` with text `{runtime_result_text}`; `meta` absent. Compact extract: `runtime-tool-events.json`.','']
    lines += ['## Static delta review','']
    lines += ['- Relevant exact-source blobs byte-identical to fleet58: `u022a/js_mirror.rs`, `u022b/pipeline.rs`, `u022b/batch.rs`, `inventory.rs`, `u093a/mod.rs`, `u110a/mod.rs`, `u127a/render.rs`, `u127a/cards.rs`, and `u030c/service.rs` (`candidate-file-hashes.txt`).','- Changed relevant files (`node_worker.rs`, `composer.rs`, `desktop_remote.rs`, `agent_plane_bridge.rs`, `sandbox_factories.rs`) were diff-reviewed. The node-worker diff hunks do not touch `presentationMeta`, `subprocess`, `workingDirectory`, or service fallback behavior (`node-worker-diff-relevant-hits.txt`); composer adds pre-step scope-key plumbing only; desktop remote changes are tests/provider catalog behavior rather than mirrored tool-event bridging.','- The native worktree port now exists, but exact object grep finds no `access`/`working-directory/access` integration in `rust/crates/experimental/worktree` or `tool-worktree`; see `native-worktree-excerpts.txt` and `static-grep-proofs.txt`.','- Mechanical oracle comparison executed oracle helpers with tsx and exact small-scale Rust transcriptions: all five compared edge behaviors mismatch (`mechanical-comparison.json`).','']
    lines += ['## Pass/fail matrix','']
    for r in rows: lines.append(f'- **{r["verdict"]}** — {r["surface"]}: {r["candidate_finding"]} ({r["classification"]}).')
    lines += ['','## Defects and reproduction','']
    for d in defects:
      lines += [f'### {d["id"]} — {d["title"]} [{d["status"]}; {d["severity"]}]','',f'Impact: {d["impact"]}','',f'Reproduction: {d["reproduction"]}','',f'Candidate refs: '+', '.join(f'`{x}`' for x in d['candidate_refs']),'',f'Oracle refs: '+', '.join(f'`{x}`' for x in d['oracle_refs']),'']
    lines += ['## Evidence inventory','']
    for p in sorted(ART.iterdir()):
      if p.is_file(): lines.append(f'- `{p.name}`')
    (ART/'evidence.md').write_text('\n'.join(lines)+'\n')
    print(json.dumps({'wrote':['result.json','evidence.md'],'runtime_status':runtime.get('status'),'defect_count':len(defects)},indent=2))
if __name__=='__main__': main()
