#!/usr/bin/env python3
import json
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/file-rwe-tools-residual')
COMMIT='71192adb8480ad4c6102f808a241edc620829e61'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
summary=json.loads((ART/'runtime-summary.json').read_text())
a=summary['analysis']
binv=json.loads((ART/'binary-verification.json').read_text())
now=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

def defect(id,title,classification,evidence,reproduction,also=None,counted=True):
    row={'id':id,'classification':classification,'counted':counted,'title':title,'evidence':evidence,'reproduction':reproduction}
    if also: row['also']=also
    return row

defects=[
 defect('RWE-NEW-01','write/edit omit sandbox escalation schema','residual', 'runtime-summary.json analysis.wire_schema_properties; oracle packages/fs/tool-fs/src/write.ts:84, edit.ts:98, sandbox.ts:44-72; candidate runtime bash schema contrast', 'Launch the exact verified binary as desktop-host in an isolated standard workspace-write session; inspect durable request/header seq 10. write has only content,file_path; edit only file_path,new_string,old_string,replace_all; bash in the same header has sandbox_permissions and justification.', also='fleet45 RWE-08'),
 defect('RWE-NEW-04','write/edit cannot execute because sandboxPolicy is methodless in the legacy JS worker','residual', 'runtime-summary.json rwe_pairs seq 17/18, 27/28, 32/33, 65/66; candidate rust/crates/cordis/src/js_bridge/node_worker.rs:5132-5205,5237-5247; native sandbox service rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:317-323,668-674; oracle write.ts:118 edit.ts:124 fs-sandbox/src/index.ts:55-67', 'In the exact runtime session ask the model to write probe.py. Every write/edit result is JS_TOOL_INVOCATION_FAILED with “this.ctx.sandboxPolicy.resolve is not a function”; probe.py is absent afterward. The outside-workspace write fails the same way before reaching containment policy.'),
 defect('RWE-04','read/write/edit system-prompt guidance absent','residual', 'runtime-summary.json first_system content_count=0 sections=[] text_length=0; oracle read.ts:69-76 write.ts:63-72 edit.ts:77-84; candidate desktop_remote.rs:792-812, backend.rs:2462-2473,2681-2688, composer.rs:2439', 'Inspect the first durable system/message seq 7 in the exact standard session: content_count=0, sections=[], text_length=0. Statically, desktop production passes only profile_tooling through open_with_options, which hardcodes profile None; systemPrompt/jsBridge attachment is inside the full-profile branch, so composition keeps the default empty SystemPrompt.', also='fleet45 RWE-04'),
 defect('RWE-03','presentation metadata and presenters are dropped, so durable result meta is always absent','residual with changed mechanism', 'runtime-summary.json rwe_result_meta_values all null; candidate node_worker.rs:3131-3142, js_bridge/mod.rs:421-442, js_mirror.rs:296-313, pipeline.rs:909-919; oracle read.ts:122-134 write.ts:104-110 edit.ts:114-118 core/tools/src/schema.ts:568-574,590-594,614-630', 'Complete successful read calls for capped.txt or big.txt and inspect durable tool/result: meta is null. The exact capture/mirror chain serializes neither presentationMeta nor presenters and hardcodes the native facets to None.', also='fleet45 RWE-03'),
 defect('RWE-NEW-02','read isConcurrencySafe is dropped by JS capture/mirror','residual', 'oracle read.ts:137 and core/tools/src/schema.ts:626-630; candidate node_worker.rs:3131-3142 omits the facet, js_mirror.rs:310 hardcodes is_concurrency_safe None', 'Static exact-source inspection: no runtime wire/scheduling facet can appear because it is never captured from the oracle tool definition.'),
 defect('RWE-NEW-03','astral UTF-16 boundary read output drops the bridge response and times out for 300 seconds','residual with changed transport mechanism', 'runtime-summary.json astral_read_result text “node worker timed out after 300s”; oracle read-render.ts:69-70,141-144; candidate node_worker.rs:303-315,7322; rust/Cargo.lock:11997-12000 serde_json 1.0.154 and serde-json-surrogate-excerpt.txt', 'Create a line whose 2000th UTF-16 unit is a high surrogate (1999 ASCII chars then an astral character), read offset 1 limit 1. Exact runtime result seq 54 is JS_TOOL_INVOCATION_FAILED after a 300-second node-worker timeout.', also='fleet45 RWE-07'),
 defect('RWE-ADJ-01','standard preset exposes apply_patch contrary to oracle config','residual adjacent wire drift', 'candidate rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:27-30 applyPatch true vs oracle packages/bundle/web-app/presets/standard.patch.yml:27-31 applyPatch false; runtime wire includes apply_patch', 'Compare exact preset YAML and inspect first durable request/header tool list.', counted=False),
]
rows=[
 {'check':'binary manifest exact candidate, sha256, size, mtime','result':'pass','evidence':'binary-verification.json exact_match=true for dsh and dsh-gpui'},
 {'check':'static inspection uses exact candidate git-show source','result':'pass','evidence':'candidate-rwe-excerpts.txt; static-analysis.json; candidate-vs-fleet55-file-hashes.json'},
 {'check':'production read/write/edit tools present in request/header','result':'pass','evidence':'runtime-summary.json analysis.wire_schema_properties'},
 {'check':'write/edit sandbox escalation schema matches oracle','result':'fail','defect':'RWE-NEW-01 / fleet45 RWE-08','evidence':'runtime write content,file_path and edit file_path,new_string,old_string,replace_all only; bash has sandbox_permissions+justification'},
 {'check':'read/write/edit system-prompt guidance reaches durable/model-facing prompt','result':'fail','defect':'RWE-04','evidence':'runtime first system seq 7 content_count=0 sections=[] text_length=0; desktop composition statically excludes full profile systemPrompt'},
 {'check':'read/write/edit presentationMeta survives into durable tool/result meta','result':'fail','defect':'RWE-03','evidence':'runtime rwe_result_meta_values all null, has_any_rwe_presentation_meta=false'},
 {'check':'read/write/edit presenter callbacks survive mirror','result':'fail-static-mechanical','defect':'RWE-03','evidence':'js_mirror.rs:311-312 hardcodes present_call/present_result None'},
 {'check':'read isConcurrencySafe survives mirror','result':'fail-static-mechanical','defect':'RWE-NEW-02','evidence':'oracle read.ts:137; js_mirror.rs:310 hardcodes None'},
 {'check':'ordinary write/edit execution and durable filesystem effect','result':'fail','defect':'RWE-NEW-04','evidence':'runtime write/edit errors this.ctx.sandboxPolicy.resolve is not a function; probe_file_exists=false'},
 {'check':'read execution for existing files','result':'pass','evidence':'runtime capped/big successful'},
 {'check':'large-file streaming behavior','result':'pass','defect':'fleet45 RWE-01 externally fixed','evidence':'runtime big_read_result success; no FS_TOO_LARGE; exact continuation footer'},
 {'check':'byte-cap footer behavior','result':'pass','defect':'fleet45 RWE-02 externally fixed','evidence':'runtime capped_read_result has_output_capped_footer=true and exact tail'},
 {'check':'astral UTF-16 boundary behavior','result':'fail','defect':'RWE-NEW-03 / fleet45 RWE-07 residual changed','evidence':'runtime astral timeout after 300s; static node_worker.rs:303-315,7322 + serde_json lone-surrogate rejection'},
 {'check':'outside-workspace write enforcement','result':'inconclusive-fail-closed-by-earlier-defect','evidence':'outside write hit sandboxPolicy projection failure before policy check; outside_file_exists=false'},
 {'check':'standard preset apply_patch exposure matches oracle','result':'fail-adjacent-not-counted','defect':'RWE-ADJ-01','evidence':'candidate standard.patch.yml:27-30 true vs oracle standard.patch.yml:27-31 false; runtime wire includes apply_patch'},
 {'check':'post-fleet55 transcript/error changes alter RWE card model behavior','result':'pass-no-lane-impact','evidence':'u127a/u127b card blobs byte-identical to fleet55; transcript diff concerns question replies and turn-error rows, not read/write/edit meta recovery'},
 {'check':'runtime process tree shutdown, temp cleanup, lock release','result':'pass','evidence':'runtime-summary shutdown_returncode=0; runtime-evidence runtime_lock_released; /tmp/dsh56-rwe-fehlis6e removed'},
]
matrix={'generated_at':now,'candidate_commit':COMMIT,'rows':rows}
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
fleet45={
 'RWE-01_large_file_streaming':'fixed externally: exact runtime big.txt 10MiB+1 read succeeded without FS_TOO_LARGE',
 'RWE-02_byte_cap_footer':'fixed externally: exact runtime capped read emitted oracle Output capped footer',
 'RWE-03_result_meta':'residual: all exact runtime RWE result meta values null; bridge drops all presentationMeta mechanically',
 'RWE-04_system_prompt':'residual: exact runtime first system message empty; desktop composition still excludes full-profile systemPrompt',
 'RWE-05_mutation_serialization':'stale architecture/not proven: oracle fs service owns per-target mutation serialization, but write currently fails earlier through sandboxPolicy projection',
 'RWE-06_observation_owner_identity':'stale architecture/not proven: observation-policy row remains disabled and old native implementation is not the production path',
 'RWE-07_astral_truncation':'residual changed mechanism: exact runtime bridge timeout after 300s',
 'RWE-08_sandbox_escalation':'residual and worsened: schema still absent and write/edit execution fails before policy resolution',
}
result={
 'lane':'file-rwe-tools-residual','status':'fail','candidate_commit':COMMIT,'central_commit':COMMIT,'oracle_commit':ORACLE,
 'artifact_dir':str(ART),'binary_built_at':binv['built_at'],'binary_verified_at':binv['verified_at'],
 'runtime_lock_acquired_at':summary['lock_acquired_at'],'runtime_launch_at':summary['launch_at'],'runtime_ready_at':summary['ready_at'],'runtime_collection_finished_at':summary['collection_finished_at'],
 'screenshot_at':None,'screenshot_reason':'headless desktop-host RPC probe; no GUI window launched','defect_count':sum(1 for d in defects if d['counted']),'defects':defects,
 'fleet45_overlap':fleet45,
 'fleet55_immediate_baseline_classification':{
   'decisive_bridge_capture_mirror_pipeline_card_files':'byte-identical to fleet55 (candidate-vs-fleet55-file-hashes.json)',
   'composer':'changed only for request/context/cache accounting in this lane; prompt capture/mirror behavior unchanged',
   'desktop_remote/backend':'post-fleet55 profile_llm/settings changes do not attach systemPrompt or jsBridge to desktop production; open_with_options still passes no full profile',
   'conclusion':'all six counted fleet55 defects remain residual at exact candidate; no relevant defect is fixed'
 },
 'positive_runtime_facts':['read/write/edit are present on the model wire','existing-file read executes','10MiB+1 read succeeds','byte cap footer matches oracle exactly','outside file did not exist after failed write','candidate now records request/context seq 11 with provider/model, an additive durable event unrelated to the defects'],
 'negative_runtime_facts':['write/edit fail for every attempted mutation','probe.py absent after writes','all RWE result meta values null','system prompt empty','astral read times out after 300s','write/edit schemas omit sandbox escalation fields'],
 'artifact_notes':'runtime-evidence.jsonl was compacted by removing duplicate intermediate polling response bodies after extraction; final durable events and compact RWE rows remain. session-events-all-pages.json and __pycache__ were removed. No binaries, node_modules, payload caches, target dirs, or large runtime state copied. Temp tree removed by probe.',
 'generated_at':now,
 'summary':'FAIL: exact serialized runtime plus static oracle comparison found six counted RWE defects at 71192adb. Write/edit schemas still omit sandbox escalation fields; the desktop system prompt is empty; all RWE durable result meta is null; read concurrency metadata is dropped; write/edit fail because ctx.sandboxPolicy is methodless; astral-boundary reads time out after 300s because serde_json rejects the lone-surrogate bridge frame. Big-file streaming and byte-cap footer remain externally fixed. Post-fleet55 edits do not fix this lane; request/context is additive, while bridge/capture/mirror/pipeline/card files are byte-identical. Adjacent uncounted apply_patch preset drift is also recorded.'
}
(ART/'result.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')
# Evidence markdown, concise but with exact reproduction and refs.
md=f'''# fleet56 file-rwe-tools-residual evidence

Candidate: `{COMMIT}`  
Oracle: `{ORACLE}`  
Artifact directory: `{ART}`  
Verdict: **fail — 6 counted defects**. Generated at `{now}`.

## Runtime provenance

- Manifest/build: `{binv['built_at']}`; binary verification at `{binv['verified_at']}`; both `dsh` and `dsh-gpui` sha256/size match `/Users/devin/dsh-fleet56-runtime/build-manifest.json` exactly.
- Serialized lock acquired: `{summary['lock_acquired_at']}`; owner/pid written under `/tmp/dsh56-runtime-lock` and released at the end.
- Launched: `{summary['launch_at']}` as `/Users/devin/dsh-fleet56-runtime/dsh desktop-host /Users/devin/dsh-central-baea <isolated-profile>` from an isolated workspace.
- Backend ready: `{summary['ready_at']}`; collection finished: `{summary['collection_finished_at']}`; shutdown return code `{summary['shutdown_returncode']}`.
- Screenshot: not applicable; this lane uses the headless desktop-host RPC/durable-event surface, not a GPUI window.
- Temp tree `/tmp/dsh56-rwe-fehlis6e` was removed; the lock was released before another lane acquired it.

## Exact runtime facts

- First durable `system/message` seq 7: `content_count=0`, `sections=[]`, `text_length=0`; no read/write/edit guidance.
- `request/header` seq 10 exposes read/write/edit. Schemas: read `{a['wire_schema_properties']['read']}`, write `{a['wire_schema_properties']['write']}`, edit `{a['wire_schema_properties']['edit']}`. Bash in the same header has `sandbox_permissions` and `justification`. `apply_patch` is also exposed.
- Durable mutation pairs: write seq 17/18, edit seq 27/28, write seq 32/33, outside write seq 65/66 all fail with `JS_TOOL_INVOCATION_FAILED` and `this.ctx.sandboxPolicy.resolve is not a function`. `probe.py` does not exist afterward; the outside target does not exist.
- Successful reads: capped seq 42/43 and big seq 47/48. Both durable results have `meta: null`.
- capped read tail: `(Output capped. Showing lines 1-1248. Use offset=1249 to continue.)`.
- big read of 10 MiB + 1 byte succeeds with `(Showing lines 1-1 of 1310721. Use offset=2 to continue.)`; no `FS_TOO_LARGE`.
- astral read seq 52/54 fails after 300 seconds: `Error: JS bridge transport error: node worker timed out after 300s during invoke`.
- `request/context` seq 11 is present with provider/model; this is additive post-fleet55 context/cache accounting evidence, not a fix for any RWE defect.

## Static oracle comparison

Static inspection used `git show {COMMIT}:path` only, never the mutable parent branch. `candidate-rwe-excerpts.txt` and `oracle-rwe-excerpts.txt` contain line-numbered excerpts.

1. Oracle prompt guidance exists at `packages/fs/tool-fs/src/read.ts:69-76`, `write.ts:63-72`, and `edit.ts:77-84`. Desktop production still does not attach the full profile `systemPrompt`/JS bridge: `rust/apps/dsh/src/desktop_remote.rs:792-812` calls `BrowserBackend::open_with_options`; `rust/apps/web/src/backend.rs:2462-2473` hardcodes profile `None`; the `with_system_prompt`/`with_js_bridge` calls are inside the full-profile branch at `backend.rs:2681-2688`; `composer.rs:2439` otherwise starts with `SystemPrompt::new()`.
2. Oracle write/edit schema spreads sandbox escalation fields at `write.ts:84`, `edit.ts:98`, defined at `sandbox.ts:44-72`. Runtime confirms their absence.
3. Oracle metadata exists at `read.ts:122-134`, `write.ts:104-110`, `edit.ts:114-118`; `defineTool` preserves metadata/presenters/concurrency at `packages/core/tools/src/schema.ts:568-574,590-594,614-630`. Candidate capture `node_worker.rs:3131-3142` omits them; Rust capture `js_bridge/mod.rs:421-442` has no fields; mirror `js_mirror.rs:296-313` hardcodes `presentation_meta`, `is_concurrency_safe`, `present_call`, `present_result` to `None`; durable pipeline `pipeline.rs:909-919` therefore writes null meta.
4. `sandbox-policy` is native at `sandbox_factories.rs:317-323,668-674`. The worker's projection list `node_worker.rs:5132-5205` has no method projection for it, while lookup falls through to a methodless `{{}}` at `node_worker.rs:5237-5247`. Runtime confirms the resulting failure.
5. Oracle UTF-16 truncation uses `substring` and preserves lone surrogates (`read-render.ts:69-70,141-144`). Candidate JS writes `JSON.stringify` at `node_worker.rs:7322`; Rust drops unparsable frames at `node_worker.rs:303-315`; exact locked `serde_json` 1.0.154 rejects lone leading surrogates (`serde-json-surrogate-excerpt.txt`).
6. GPUI card models still require the missing metadata (`u127a/cards.rs:153-225,276-330`; `u127b/cards.rs:73-127`), and those files are byte-identical to fleet55. Post-fleet55 transcript changes concern question replies/turn-error rows and do not recover read/write/edit metadata.

## Defects

'''
for d in defects:
    md+=f"### {d['id']} — {d['title']}\n\nClassification: **{d['classification']}**{'; counted' if d['counted'] else '; adjacent/not counted'}.\n\nEvidence: {d['evidence']}\n\nReproduction: {d['reproduction']}\n\n"
md+='''## Fleet45 overlap

| item | fleet56 classification |
|---|---|
'''
for k,v in fleet45.items(): md+=f'| {k} | {v} |\n'
md+='''
## Artifact index

- `result.json`, `pass-fail-matrix.json` — machine-readable verdicts.
- `binary-verification.json` — exact binary hashes, sizes, mtimes, build time, verification time.
- `runtime-summary.json`, `runtime-event-analysis.json`, `runtime-rwe-durable-events.json`, `runtime-live-extraction.json` — exact runtime facts.
- `runtime-evidence.jsonl` — compacted lifecycle plus first/final event pages; duplicate intermediate polling bodies removed after extraction.
- `runtime_probe.py`, `runtime-probe.stdout.log`, `runtime-probe.stderr.log`, `runtime-probe.exitcode`, `host.stderr.log`, `host-log-excerpt.txt` — execution provenance/logs.
- `static-analysis.json`, `static_validate.py`, `candidate-rwe-excerpts.txt`, `oracle-rwe-excerpts.txt`, `serde-json-surrogate-excerpt.txt`, `candidate-vs-fleet55-file-hashes.json` — exact-source/oracle evidence.
- `commands.log` — command provenance.

No binaries, node_modules, isolated-home payload caches, `.tmp` extraction trees, target directories, or large runtime state are present. Temporary runtime state was deleted.
'''
(ART/'evidence.md').write_text(md)
print(json.dumps({'wrote':['result.json','pass-fail-matrix.json','evidence.md'],'defect_count':result['defect_count']},indent=2))
