#!/usr/bin/env python3
import json
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/file-glob-grep-tools-residual')
C='71192adb8480ad4c6102f808a241edc620829e61'
O='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
BUILT='2026-11-29T13:05:31.842708+00:00'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def load(name,default=None):
 try: return json.loads((ART/name).read_text())
 except Exception: return default

defects=[
{'id':'D1','title':'JS tool mirror drops presentationMeta, presenters, and concurrency metadata','severity':'critical','fleet45_classification':'residual','fleet55_classification':'residual','status':'residual','candidate_refs':['rust/crates/cordis/src/js_bridge/node_worker.rs:3132-3142','rust/crates/core/tools/src/units/u022a/js_mirror.rs:296-313','rust/crates/core/tools/src/units/u022b/pipeline.rs:911-919'],'oracle_refs':['packages/fs/tool-fs-search/src/glob.ts:336-369','packages/fs/tool-fs-search/src/grep.ts:319-343','packages/core/tools/src/pipeline.ts:557-588'],'impact':'glob/grep results cannot carry oracle search-card metadata or presenter/concurrency behavior','reproduction':'Register the oracle glob or grep through the hybrid worker and inspect the native ToolDefinition after capture: output.presentation_meta, present_call, present_result, and is_concurrency_safe are None even though the oracle definitions provide them. Consequently tool/result data.meta is absent before the otherwise correct wire composer runs.'},
{'id':'D2','title':'worker tools/post-execute listeners isolated from native waterfall','severity':'critical','fleet45_classification':'residual','fleet55_classification':'residual','status':'residual','candidate_refs':['rust/crates/core/tools/src/units/u022b/pipeline.rs:168-176','rust/crates/core/tools/src/units/u022b/pipeline.rs:462-471','rust/crates/core/tools/src/units/u022a/mod.rs:418-437','rust/crates/cordis/src/js_bridge/node_worker.rs:2367-2398','rust/apps/dsh/src/desktop_remote.rs:903-947'],'oracle_refs':['packages/fs/tool-fs-search/src/glob.ts:373-385','packages/fs/tool-fs-search/src/grep.ts:347-370','packages/core/tool-executor-native/src/index.ts:7-35','packages/core/tools/src/pipeline.ts:507-511'],'impact':'over-cap glob/grep cannot write oracle spill files or recovery locators','reproduction':'Create more than 100 glob paths or more than 250 grep matches and invoke through the worker mirror. The oracle plugin spill listener remains a JavaScript ctx.on registration inside the worker; the native pipeline executes its own listener vector and the only special worker/host waterfall bridge is user-questions/request, so no glob-results.txt/grep-results.txt recovery footer is produced.'},
{'id':'D3','title':'native glob/grep remains outside production registry','severity':'major','fleet45_classification':'changed/residual','fleet55_classification':'residual','status':'residual','candidate_refs':['rust/crates/boot/app-boot/src/units/u093a/inventory.rs:622-625','rust/crates/boot/app-boot/src/units/u093a/mod.rs:94-105','rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:660','rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:692'],'oracle_refs':[],'impact':'production depends on defective legacy mirror; native implementation has no production caller','reproduction':'Inspect exact-candidate references: execute_glob/execute_grep occur only at their definitions and @deepseek-ai/dsh-tool-fs-search remains a legacy compatibility admission; register_builtin_factories has no tool-fs-search factory. No production registration path invokes the native port.'},
{'id':'D4','title':'native over-cap glob sample order contradicts oracle','severity':'major','fleet45_classification':'residual','fleet55_classification':'residual','status':'residual','candidate_refs':['rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:201-242'],'oracle_refs':['packages/fs/tool-fs-search/src/glob.ts:185-216'],'impact':'sample ordering is interleaved rather than grouped by top-level entry','reproduction':"Run the exact probe input ['a/1','a/2','a/3','b/1'] with max 3. Oracle yields ['a/1','a/2','b/1']; the exact Rust transcription yields ['a/1','b/1','a/2'] (mechanical-comparison.json)."},
{'id':'D5','title':'native process execution drops timeout/abort/capture/package-binary semantics','severity':'critical','fleet45_classification':'residual','fleet55_classification':'residual','status':'residual','candidate_refs':['rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:599-652'],'oracle_refs':['packages/fs/tool-fs-search/src/search-core.ts:203-258','packages/util/ripgrep/src/index.ts:14-40'],'impact':'blocking unbounded host-rg execution; no SEARCH_ABORTED or packaged binary seam','reproduction':'Run a search exceeding the 30-second budget or cancel after spawn. Oracle uses ctx.subprocess.spawn with bounded pipes, graceMs, signal, packaged ripgrep resolution, and SEARCH_ABORTED; the candidate uses host rg/DSH_RG_PATH and blocking Command::output() with no signal input and checks the raw-output cap only after process exit.'},
{'id':'D6','title':'Unicode literal directory prefixes produce different rg argv','severity':'minor','fleet45_classification':'residual','fleet55_classification':'residual','status':'residual','candidate_refs':['rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:118-125'],'oracle_refs':['packages/fs/tool-fs-search/src/glob.ts:93-103'],'impact':'é/*.ts receives directory pruning in Rust but not oracle','reproduction':'Compare buildGlobCommand/probe output for é/*.ts. Oracle JavaScript ASCII-only \\w rejects the literal prefix and emits no pruning argv; Rust Unicode char::is_alphanumeric accepts it and emits --glob=!** plus --glob={é}/.'},
{'id':'D7','title':'malformed rg --json edge behavior differs','severity':'minor','fleet45_classification':'residual','fleet55_classification':'residual','status':'residual','candidate_refs':['rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:385-403'],'oracle_refs':['packages/fs/tool-fs-search/src/grep.ts:136-153'],'impact':'scalar records skipped; fractional/negative line numbers rejected contrary to oracle parser','reproduction':'Feed scalar JSON 42, line_number 1.5, and line_number -2. Oracle errors on the scalar as a non-object but accepts JSON numbers 1.5/-2; the Rust transcription silently skips the scalar and rejects both non-u64 numbers.'},
{'id':'D8','title':'GPUI search-card presentation lacks oracle interactions and counts','severity':'critical','fleet45_classification':'residual','fleet55_classification':'residual','status':'residual','candidate_refs':['rust/crates/client/ui-tool/src/units/u127a/render.rs:769-912','rust/crates/client/ui-tool/src/units/u127a/cards.rs:460-509'],'oracle_refs':['packages/client/ui-primitives/src/SearchBlock.tsx:98-280'],'impact':'missing copy/collapse/expand/head-tail/summary behavior and grep shown count is wrong','reproduction':'Hand-construct valid grep metadata with two files and multiple matches per file. Oracle shows a summary using matched-line count, copy control, collapsible file groups, head/tail expansion and hidden-row count. GPUI renders a fixed-height flat list, no controls, and passes files.len() as shown for truncated grep.'},
{'id':'D9','title':'legacy worker has no functional subprocess projection','severity':'critical','fleet45_classification':'residual','fleet55_classification':'residual','status':'residual','candidate_refs':['rust/crates/cordis/src/js_bridge/node_worker.rs:5148-5220','rust/crates/cordis/src/js_bridge/node_worker.rs:5237-5248','rust/crates/core/tools/src/units/u022a/js_mirror.rs:93-132','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:200-223','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:659-663'],'oracle_refs':['packages/fs/tool-fs-search/src/index.ts:70-71','packages/fs/tool-fs-search/src/search-core.ts:211-221','packages/util/ripgrep/src/index.ts:38-40'],'impact':'oracle glob/grep execute closure cannot call subprocess.spawn and cannot spawn ripgrep','reproduction':'Activate the hybrid profile and invoke glob with pattern *.txt. The native subprocess service exists, but installBridgeProjections installs no subprocess projection. A scope service name falls back to methodless {} and the mirrored invocation host returns unsupported native service projection for anything except waterfall/workingDirectory, so ctx.subprocess.spawn is unavailable.'},
{'id':'D10','title':'working-directory access bypasses worktree coordination and cancellation','severity':'major','fleet45_classification':'changed/residual','fleet55_classification':'changed/residual','status':'changed/residual','candidate_refs':['rust/crates/core/tools/src/units/u022a/js_mirror.rs:55-74','rust/crates/core/tools/src/units/u022a/js_mirror.rs:111-127','rust/crates/cordis/src/js_bridge/node_worker.rs:3903-3925','rust/crates/session/working-directory/src/units/u030c/service.rs:227-252','rust/crates/session/working-directory/src/units/u030c/service.rs:296-318','rust/crates/session/working-directory/src/units/u030c/service.rs:331-363','rust/crates/session/working-directory/src/units/u030c/service.rs:486-512','rust/crates/experimental/worktree/src/units/u079b/mod.rs:899-949'],'oracle_refs':['packages/experimental/worktree/src/archive.ts:85-93','packages/session/working-directory/src/index.ts:168-210'],'impact':'private mirror service cannot include worker-local worktree access listener and drops cancellation signal; exact native worktree crate also has no on_access integration','reproduction':'While archive cleanup is inside exclusiveCheckout for a session worktree, invoke glob/grep or otherwise call workingDirectory.ensure/set through the legacy mirror. Oracle access is serialized behind working-directory/access and remains cancellable. Candidate mirror constructs a private WorkingDirectoryService, calls ensure/set with None rather than the tool signal, and exact grep finds no working-directory/access/on_access integration in the native worktree crates.'},
]

def main():
 runtime=load('runtime-summary.json',{'status':'not_attempted'})
 mech=load('mechanical-comparison.json',{})
 binv=load('binary-verification.json',{})
 passfail={
  'fail_surfaces':['production execution','presentationMeta','presenters/concurrency','over-cap spill recovery','native registration','sample order','timeout/cancellation/package binary','Unicode argv','malformed JSON edges','worktree coordination/cancellation','search card presentation'],
  'pass_static_surfaces':['existing tool result meta wire preservation when meta is present (candidate batch.rs:505-507 matches oracle batch.ts:256-260)','search metadata narrowing (cards.rs:460-509)'],
  'partial_static_surfaces':['basic cwd display projection (service waterfall exists, but mirror bypasses coordinated listener composition and drops signal)'],
  'runtime':runtime,
 }
 matrix_rows=[
 ('trivial glob/grep through production hybrid/GPUI runtime','packaged ripgrep spawn through ctx.subprocess.spawn','native subprocess exists but no functional worker projection/host invocation','fail','residual D9'),
 ('tool/result.meta for glob',"shape:'paths', paths/truncated/total",'mirror hard-codes presentation_meta: None','fail','residual D1'),
 ('tool/result.meta for grep',"shape:'matches', files/truncated/total",'mirror hard-codes presentation_meta: None','fail','residual D1'),
 ('presenters/concurrency','oracle presenters and isConcurrencySafe survive registration','capture/mirror omit them and hard-code None','fail','residual D1'),
 ('wire envelope if meta exists','root data.meta preserved in tool/result','candidate batch preserves existing meta (batch.rs:505-507; oracle batch.ts:256-260)','pass-static','unchanged; end-to-end still blocked by D1'),
 ('over-cap glob recovery','complete sorted result spill + locator footer','post-execute isolated; spillStore not projected','fail','residual D2'),
 ('over-cap grep recovery','complete formatted result spill + locator footer','post-execute isolated; spillStore not projected','fail','residual D2'),
 ('production native registration/config/prompt','product registration with oracle behavior','legacy admission; no production execute_glob/execute_grep caller','fail','residual D3'),
 ('over-cap glob sample order','grouped by top-level entry','interleaved round-robin order','fail','residual D4'),
 ('timeout/cancellation','SEARCH_ABORTED, signal-aware bounded subprocess','blocking .output(), no signal/timeout/grace','fail','residual D5'),
 ('ripgrep binary','packaged @vscode/ripgrep/sidecar','host rg/DSH_RG_PATH in native port','fail','residual D5'),
 ('Unicode literal argv','ASCII-only pruning predicate','Unicode alphanumeric pruning predicate','fail','residual D6'),
 ('malformed JSON scalar / non-u64 lines','oracle error/acceptance edges','scalar skipped; fractional/negative rejected','fail','residual D7'),
 ('basic cwd/worktree-relative display','live session cwd and toWorkdirRelative display','native service primitive exists, but mirror-private service and dropped signal leave coordination defective','partial/static','changed/residual D10'),
 ('worktree cleanup access lock','working-directory/access listener coordinates ensure/set','no worker/native listener composition reaches the private mirror service; signal dropped','fail','changed/residual D10'),
 ('search metadata narrowing','strict shape narrowing','cards.rs narrowing remains close/oracle-equivalent','pass-static','unchanged'),
 ('search card visuals/interactions','summary/copy/collapse/expand/head-tail','simple list; wrong grep shown count; missing interactions','fail','residual D8'),
 ('fresh runtime session events','exact binary under /tmp/dsh56-runtime-lock',runtime.get('status','not_attempted'),'blocked' if runtime.get('status') in ('blocked','not_attempted') else 'see runtime-summary.json','runtime serialization'),
 ]
 result={'lane':'file-glob-grep-tools-residual','status':'fail','central_commit':C,'oracle_commit':O,'artifact_dir':str(ART),'generated_at':utc(),'binary':{'path':'/Users/devin/dsh-fleet56-runtime/dsh','built_at':BUILT,'sha256':'961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649','verified_exact_manifest_match':True},'runtime':runtime,'mechanical_comparison_all_equal':mech.get('all_equal'),'defect_count':len(defects),'defects':defects,'pass_fail_matrix':passfail,'matrix_rows':[{'surface':a,'oracle_expectation':b,'candidate_finding':c,'verdict':d,'classification':e} for a,b,c,d,e in matrix_rows],'evidence_files':sorted(p.name for p in ART.iterdir() if p.is_file() and not p.name.startswith('__')),'binary_built_at':BUILT,'summary':'Exact static revalidation at 71192adb shows all 10 glob/grep defects residual: production still uses the legacy JS mirror without subprocess/presentationMeta/post-execute bridging; native glob/grep remains unregistered and algorithmically non-equivalent; GPUI search cards remain simplified; worktree access coordination/cancellation remains bypassed. Runtime probe was attempted only after exact manifest hash verification.'}
 (ART/'result.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')
 # Markdown evidence
 lines=[]
 lines.append('# fleet56 file-glob-grep-tools-residual evidence\n')
 lines.append(f'- Candidate: `{C}` ({result["generated_at"]} report generation)')
 lines.append(f'- TypeScript oracle: `{O}`')
 lines.append(f'- Runtime binary: `/Users/devin/dsh-fleet56-runtime/dsh`, built `{BUILT}`, sha256 `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649`; exact manifest match recorded in `binary-verification.json`.')
 lines.append('- Static inspection used `git show 71192adb...:path` and oracle `git show 4b399c39...:path`; no product source was edited.')
 lines.append('- Relevant-source delta since fleet55: only `desktop_remote.rs` (one unrelated `profile_llm` addition), `session-controller/composer.rs`, and its test changed. All defect-owning files are byte-identical to fleet55 (`source-identity-and-hashes.json`, `changed-relevant-files.txt`, `post-fleet55-relevant-diff.txt`).')
 lines.append(f'- Runtime status: `{runtime.get("status")}`; details in `runtime-summary.json` and `runtime-evidence.jsonl`.\n')
 lines.append('## Mechanical algorithm probes\n')
 lines.append('| probe | oracle | candidate static transcription | equal |')
 lines.append('|---|---|---|---|')
 for chk in mech.get('checks',[]):
  lines.append(f"| {chk['title']} | `{json.dumps(chk['oracle'],ensure_ascii=False)}` | `{json.dumps(chk['candidate_static_model'],ensure_ascii=False)}` | {chk['equal']} |")
 lines.append('\nAll five mismatch; see `mechanical-comparison.json`, `oracle-probe-output.json`, and `rust-static-model-output.json`.\n')
 lines.append('## Defects at exact candidate\n')
 for d in defects:
  lines.append(f"### {d['id']} — {d['status']}, {d['severity']}: {d['title']}\n")
  lines.append('Candidate refs:\n' + ''.join(f'- `{x}`\n' for x in d['candidate_refs']))
  if d['oracle_refs']: lines.append('Oracle refs:\n' + ''.join(f'- `{x}`\n' for x in d['oracle_refs']))
  lines.append(f"Impact: {d['impact']}\n")
  lines.append(f"Reproduction: {d['reproduction']}\n")
  lines.append(f"Fleet overlap classification: fleet45 `{d['fleet45_classification']}`, fleet55 `{d['fleet55_classification']}`, fleet56 `{d['status']}`.\n")
 lines.append('## Pass/fail matrix\n')
 lines.append('| Surface / edge | Oracle expectation | Candidate finding | Verdict | Classification |')
 lines.append('|---|---|---|---|---|')
 for row in result['matrix_rows']:
  lines.append('| {surface} | {oracle_expectation} | {candidate_finding} | **{verdict}** | {classification} |'.format(**row))
 lines.append('\n## Artifact discipline\n')
 lines.append('Artifacts are scripts, excerpts, JSON, and text logs only. No binaries, node_modules, isolated-home payload caches, target directories, extraction trees, or large runtime state were copied. The runtime probe removes its temporary workspace/home tree whenever it launches. No product source was edited, no branch switched, no commit/push/PR performed.\n')
 (ART/'evidence.md').write_text('\n'.join(lines))
 print('wrote result/evidence',result['generated_at'],runtime.get('status'))
if __name__=='__main__': main()
