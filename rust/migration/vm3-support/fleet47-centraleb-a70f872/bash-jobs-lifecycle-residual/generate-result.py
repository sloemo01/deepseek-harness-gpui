import json,datetime,pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/bash-jobs-lifecycle-residual')
fleet45=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/bash-jobs-lifecycle-residual')
commit='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
fleet45_commit='94dca89161d346718661593dcac0d0b06be36273'
oracle_commit='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
now=datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z')
base=json.load(open(fleet45/'defects.json'))
ref_updates={
'BASH-SCHEMA-BACKGROUND':['rust/apps/web/src/backend.rs:2356-2366'],
'BASH-BG-ACK-TEXT':['rust/apps/web/src/backend.rs:1701-1750','rust/apps/web/src/backend.rs:2367-2372','rust/apps/web/src/backend.rs:2424-2435'],
'BASH-CWD-PROJECTION':['rust/apps/web/src/backend.rs:1802-1808','rust/apps/web/src/backend.rs:2411-2416'],
'BASH-ENV-BUILTINS':['rust/apps/web/src/backend.rs:2196-2214','rust/apps/web/src/backend.rs:2447-2465'],
'BASH-SPILL-LOSS':['rust/apps/web/src/backend.rs:1752-1798','rust/apps/web/src/backend.rs:2224-2238','rust/apps/web/src/backend.rs:2511-2512','rust/apps/web/src/backend.rs:2532-2533'],
'JOBS-OUTPUT-CONCURRENCY':['rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:679-701'],
'JOBS-WAITER-LEAK':['rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:837-865','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:1152-1170'],
'JOBS-ERROR-IDENTITY':['rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:356-405','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:826-854'],
'PROC-KILL-ESCALATION':['rust/apps/web/src/backend.rs:2315-2322','rust/apps/web/src/backend.rs:2492-2502'],
'JOBS-PRODUCTION-NOTICE-WIRING':['rust/apps/dsh/src/desktop.rs:180-195','rust/apps/dsh/src/desktop_remote.rs:690-711','rust/apps/web/src/backend.rs:2926-3032','rust/apps/web/src/backend.rs:3205-3218','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:467-503','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:511-630'],
'BASH-TIMEOUT-PROMOTION-MISSING':['rust/apps/web/src/backend.rs:2424-2435','rust/apps/web/src/backend.rs:2478-2514'],
'JOBS-KILL-LOCKOUT':['rust/apps/web/src/backend.rs:2274-2278','rust/apps/web/src/backend.rs:2315-2322','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:770-800'],
'PROC-PROCESS-GROUP-ESCAPE':['rust/apps/web/src/backend.rs:2187-2195','rust/apps/web/src/backend.rs:2438-2446','rust/apps/web/src/backend.rs:2492-2502'],
'JOBS-BASH-OUTCOME-DETAIL':['rust/apps/web/src/backend.rs:2280-2300'],
}
notes_extra={
'BASH-SCHEMA-BACKGROUND':'fleet47 exact-candidate check: register_native_bash_tool is byte-identical to fleet45; oracle background text is absent and output_schema remains open object.',
'BASH-BG-ACK-TEXT':'fleet47 exact-candidate check: bash_result_text and register_native_bash_tool are byte-identical to fleet45; the string "started background job" is absent from backend.rs.',
'BASH-CWD-PROJECTION':'fleet47 exact-candidate check: native_tool_cwd is byte-identical to fleet45.',
'BASH-ENV-BUILTINS':'fleet47 exact-candidate check: both background and foreground manual environment injection blocks are byte-identical to fleet45.',
'BASH-SPILL-LOSS':'fleet47 exact-candidate check: BashTempFiles and native_bash_job_output_source are byte-identical to fleet45; spill_path remains None.',
'JOBS-OUTPUT-CONCURRENCY':'fleet47 exact-candidate check: jobs_factories.rs is byte-identical to fleet45.',
'JOBS-WAITER-LEAK':'fleet47 exact-candidate check: execute.rs and registry.rs are byte-identical to fleet45.',
'JOBS-ERROR-IDENTITY':'fleet47 exact-candidate check: jobs_factories.rs is byte-identical to fleet45.',
'PROC-KILL-ESCALATION':'fleet47 exact-candidate check: direct bash implementation is byte-identical to fleet45; SIGTERM is absent.',
'JOBS-PRODUCTION-NOTICE-WIRING':'fleet47 exact-candidate check: direct jobs composition and BrowserJobsRegistryFacade are byte-identical to fleet45. backend.rs:3211 retains attach_controller for admission, but deliver_settlement and ToolJobsController.handle_event remain absent from the production direct path.',
'BASH-TIMEOUT-PROMOTION-MISSING':'fleet47 exact-candidate check: register_native_bash_tool is byte-identical to fleet45; timeout still kills and returns kind foreground.',
'JOBS-KILL-LOCKOUT':'fleet47 exact-candidate check: native_start_job is byte-identical to fleet45; try_lock/start_kill lockout remains.',
'PROC-PROCESS-GROUP-ESCAPE':'fleet47 exact-candidate check: direct bash implementation is byte-identical to fleet45; no process_group/pre_exec/setsid/managed range exists.',
'JOBS-BASH-OUTCOME-DETAIL':'fleet47 exact-candidate check: native_start_job is byte-identical to fleet45; zero-exit and signal detail behavior unchanged.',
}
defects=[]
for d in base:
    d=dict(d)
    d['fleet45_classification']=d.pop('classification')
    d.pop('fleet44_classification',None)
    d['classification']='residual'
    d['candidate_refs']=ref_updates[d['id']]
    d['fleet47_verification']='exact candidate source inspected with git show a70f8725f89a66a9ba425bb05e98adaf4003fe28:<path>; behavior-owning implementation remains oracle-mismatched'
    d['notes']=(d.get('notes','')+' '+notes_extra[d['id']]).strip()
    if d['id']=='JOBS-PRODUCTION-NOTICE-WIRING':
        d['actual']='GPUI desktop now enters BrowserBackend::open_with_options, but with default legacy_tools/absent plugin bridging it still uses the same direct BrowserBackend jobs composition and directly calls register_tool_jobs_tools. That helper deliberately registers only the three tools; no production direct path installs the prompt section, inbox/session observers, ToolJobsController.handle_event subscription, or deliver_settlement. The backend registry subscription at backend.rs:2946-2972 only forwards API/UI job events.'
        d['notes'] += ' desktop_remote.rs:690-711 was re-inspected because central eb changed the outer composition; the new open_with_options/plugin-manager plumbing does not alter the jobs direct path.'
    defects.append(d)
(ART/'defects.json').write_text(json.dumps(defects,indent=2)+'\n')

matrix=[
 {'id':'BG-01','surface':'run_in_background schema advertisement and output schema','status':'fail','classification':'residual','defect':'BASH-SCHEMA-BACKGROUND','oracle':'tool-bash/src/index.ts:414-512','rust':'backend.rs:2356-2366'},
 {'id':'BG-02','surface':'background start acknowledgement','status':'fail','classification':'residual','defect':'BASH-BG-ACK-TEXT','oracle':'tool-bash/src/index.ts:514-520','rust':'backend.rs:1701-1750,2367-2372,2424-2435'},
 {'id':'BG-03','surface':'job registration, owner, output pump, durable registered/settled records','status':'pass-static-with-residuals','classification':'partial-pass','oracle':'jobs-local/src/index.ts:514-700','rust':'backend.rs:2241-2325; registry.rs:514-700','notes':'Core registry/pump path is present; outcome/kill/notice defects remain separate.'},
 {'id':'BG-04','surface':'job_output consuming cursor/result delivery','status':'pass-static-with-residuals','classification':'partial-pass','oracle':'jobs-local/src/index.ts:481-498; tool-jobs/src/index.ts:460-545','rust':'registry.rs:729-752; jobs_factories.rs:732-760','notes':'Cursor/result mechanics exist; concurrency/wait/error defects remain separate.'},
 {'id':'BG-05','surface':'job_output concurrency contract','status':'fail','classification':'residual','defect':'JOBS-OUTPUT-CONCURRENCY'},
 {'id':'BG-06','surface':'wait release and exactly-once completion settlement','status':'fail','classification':'residual','defect':'JOBS-WAITER-LEAK'},
 {'id':'BG-07','surface':'job tool error identity and kill failure propagation','status':'fail','classification':'residual','defect':'JOBS-ERROR-IDENTITY'},
 {'id':'BG-08','surface':'completion notices and jobs system prompt in GPUI production composition','status':'fail','classification':'residual','defect':'JOBS-PRODUCTION-NOTICE-WIRING'},
 {'id':'BG-09','surface':'foreground timeout promotion into background job','status':'fail','classification':'residual','defect':'BASH-TIMEOUT-PROMOTION-MISSING'},
 {'id':'BG-10','surface':'job_kill reaches running process','status':'fail','classification':'residual','defect':'JOBS-KILL-LOCKOUT'},
 {'id':'BG-11','surface':'SIGTERM-to-SIGKILL termination escalation','status':'fail','classification':'residual','defect':'PROC-KILL-ESCALATION'},
 {'id':'BG-12','surface':'process-tree/managed-range termination','status':'fail','classification':'residual','defect':'PROC-PROCESS-GROUP-ESCAPE'},
 {'id':'BG-13','surface':'background bash terminal outcome detail in job_output/job_list/notices','status':'fail','classification':'residual','defect':'JOBS-BASH-OUTCOME-DETAIL'},
 {'id':'BG-14','surface':'large-output spill path/drop notices for foreground and job output','status':'fail','classification':'residual','defect':'BASH-SPILL-LOSS'},
 {'id':'BG-15','surface':'background/foreground cwd projection feeding bash jobs','status':'fail','classification':'residual','defect':'BASH-CWD-PROJECTION'},
 {'id':'BG-16','surface':'managed DSH_* environment in bash jobs','status':'fail','classification':'residual','defect':'BASH-ENV-BUILTINS'},
]
counts={}
for row in matrix: counts[row['status']]=counts.get(row['status'],0)+1
(ART/'matrix.json').write_text(json.dumps({'generated_at':now,'matrix':matrix,'status_counts':counts},indent=2)+'\n')

summary='All 14 fleet45 bash/jobs lifecycle defects remain residual at exact candidate a70f8725f89a66a9ba425bb05e98adaf4003fe28. Central eb/wave26 changed rust/apps/web/src/backend.rs overall, but every behavior-owning section for this lane is byte-identical to fleet45; the jobs crates are also byte-identical. Exact-candidate static comparison remains decisive: schema/ack mismatch, no production completion-notice/prompt wiring, no foreground timeout promotion, job_output unsafe concurrency, waiter leaks, error identity loss, kill mutex lockout, no SIGTERM escalation or process-group/tree termination, missing spill paths, wrong terminal outcome detail, cwd projection bypass, and incomplete DSH_* environment. Runtime was not launched; the runtime lock was never acquired.'
result={
 'lane':'bash-jobs-lifecycle-residual','status':'fail','generated_at':now,
 'central_commit':commit,'candidate_commit':commit,'fleet45_central_commit':fleet45_commit,'oracle_commit':oracle_commit,
 'binary_built_at':'','binary_manifest_built_at':'2026-11-29T06:54:46.166035+00:00',
 'runtime_status':'not-run/static-only: exact behavior-owning production sections are byte-identical to fleet45 and the static oracle mismatch is independently decisive. The fleet47 manifest candidate and sha256/size matched at inspection time, but no dsh/dsh-gpui process was launched and /tmp/dsh47-runtime-lock was never acquired.',
 'defect_count':len(defects),'classification_counts':{'residual':len(defects),'new':0,'fixed':0,'stale':0},
 'matrix_status_counts':counts,'summary':summary,'artifact_dir':str(ART),'matrix_file':'matrix.json','defects_file':'defects.json'
}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')

ids='\n'.join(f"| {d['id']} | {d['severity']} | residual | {d['title']} |" for d in defects)
md=f'''# fleet47 bash/jobs lifecycle residual evidence

Generated: `{now}`  
Candidate/central commit: `{commit}`  
fleet45 baseline: `{fleet45_commit}`  
TypeScript oracle: `{oracle_commit}`

## Verdict

FAIL — all 14 fleet45 bash/jobs lifecycle defects are **residual** at exact candidate `{commit}`. No relevant defect was fixed, none became stale, and no additional lane-scope defect was counted.

This is not a blind copy of fleet45. I re-inspected exact candidate blobs with `git show {commit}:<path>`, regenerated oracle/candidate excerpts, mechanically compared the TypeScript oracle, and computed byte continuity. Although `rust/apps/web/src/backend.rs` changed overall after fleet45, every behavior-owning section for this lane is byte-identical to fleet45: `bash_result_text`, `BashTempFiles`, `native_tool_cwd`, native bash process/job creation, `start_native_bash_job`, `register_native_bash_tool`, direct jobs composition, and `BrowserJobsRegistryFacade`. The three jobs implementation crates are byte-identical whole files. See `blob-continuity.json`.

## Runtime status

Static-only, not blocked. Runtime execution was unnecessary because exact candidate source is independently decisive for each mismatch. The fleet47 binary manifest was present and matched candidate `{commit}`; both binary sha256 and size values matched (`binary-verification.json`). No `dsh`/`dsh-gpui` process was launched, no screenshot was taken, and `/tmp/dsh47-runtime-lock` was never acquired. During artifact generation the lock was observed held by other lanes; see `runtime-lock-evidence.txt`.

## Key exact-candidate facts

- `rust/apps/web/src/backend.rs:2364` still says only `Run this command as a background job and return its job id.`; oracle `packages/shell/tool-bash/src/index.ts:433-435` requires collect/kill/no-timeout text.
- `rust/apps/web/src/backend.rs:2366` still advertises `output_schema {{"type":"object","additionalProperties":true}}`; oracle `packages/shell/tool-bash/src/index.ts:449-512` is a closed oneOf including promoted output and spillPath.
- `rust/apps/web/src/backend.rs:1701-1750` has no background-kind render branch; oracle `packages/shell/tool-bash/src/index.ts:514-520` renders exactly `started background job <jobId>`.
- `rust/apps/web/src/backend.rs:2424-2435` registers a job only for explicit `run_in_background`; `2478-2514` kills foreground timeout instead of oracle promotion (`packages/shell/tool-bash/src/index.ts:553-567`).
- `rust/apps/web/src/backend.rs:2274-2278` holds the child mutex across `wait`; `2315-2322` uses `try_lock` in cancel and silently succeeds even when no signal is sent.
- No `process_group`, `pre_exec`, `setsid`, or `SIGTERM` exists in the direct bash implementation (`excerpts/production-process-grep.txt`).
- `rust/apps/web/src/backend.rs:2926-3032` only forwards registry events to API/UI consumers. `3205-3218` directly registers tools. `deliver_settlement` and `.handle_event(` are absent from backend.rs; the full plugin wiring in `jobs_factories.rs:511-630` is not on this production direct path.
- `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs`, `rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs`, and `rust/crates/jobs/jobs-local/src/units/u039c/registry.rs` are byte-identical to fleet45, preserving the job_output concurrency, waiter cleanup, and error-identity defects.

## Defect classification matrix

| defect | severity | fleet47 classification | title |
|---|---:|---|---|
{ids}

Detailed reproduction steps, oracle refs, and candidate refs are in `defects.json`; the pass/fail matrix is in `matrix.json`.

## Artifact index

- `result.json` — machine-readable lane verdict.
- `matrix.json` — BG-01..BG-16 pass/fail matrix.
- `defects.json` — 14 residual defect records with oracle/candidate refs and reproduction steps.
- `static-mechanical-checks.json` — exact expected/actual fragments and boolean presence facts.
- `blob-continuity.json` — whole-file and behavior-section byte continuity from fleet45 to fleet47 candidate.
- `binary-verification.json` — fleet47 manifest and sha256/size verification.
- `excerpts/` — exact candidate and TypeScript oracle numbered source excerpts plus grep evidence.
- `commands.log` — exact logical commands/extractions used by the generator.
- `runtime-lock-evidence.txt` — serialization evidence; this lane did not acquire the lock.
- `timestamps.txt` — manifest/binary/artifact timestamps.
'''
(ART/'evidence.md').write_text(md)
print(json.dumps({'wrote':True,'defect_count':len(defects),'generated_at':now},indent=2))
