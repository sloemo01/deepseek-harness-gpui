import json,datetime,pathlib,os
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/bash-jobs-lifecycle-residual')
now=datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z')
commit='94dca89161d346718661593dcac0d0b06be36273'; oracle_commit='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'; old='2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'
D=[]
def defect(id,severity,title,oracle,rust,expected,actual,repro,overlap_note=''):
 D.append({'id':id,'severity':severity,'classification':'residual','fleet44_classification':('new' if id in {'JOBS-PRODUCTION-NOTICE-WIRING','BASH-TIMEOUT-PROMOTION-MISSING','JOBS-KILL-LOCKOUT','PROC-PROCESS-GROUP-ESCAPE','JOBS-BASH-OUTCOME-DETAIL'} else 'residual'),'title':title,'oracle_refs':oracle,'candidate_refs':rust,'expected':expected,'actual':actual,'reproduction':repro,'notes':overlap_note})
defect('BASH-SCHEMA-BACKGROUND','major','bash run_in_background schema and output schema are not oracle-exact',
 ['packages/shell/tool-bash/src/index.ts:414-435','packages/shell/tool-bash/src/index.ts:449-512'],
 ['rust/apps/web/src/backend.rs:2257-2282'],
 'Exact oracle description text; timeout text describes promotion semantics; workdir text matches; run_in_background says "Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies."; output is a closed oneOf covering background/promoted/foreground including spillPath.',
 'Production direct schema uses shortened paraphrases, hard-coded 120000/600000 timeout text, a shortened background description, and output_schema {"type":"object","additionalProperties":true}; no promoted/closed output schema or spillPath contract is advertised.',
 'Inspect the model-facing bash tool schema in the GPUI production backend and compare field-by-field with the oracle schema. The mismatch is static; no model call is required.',
 'Schema overlap with foreground lane is included here because background advertisement is part of this lane.')
defect('BASH-BG-ACK-TEXT','critical','background start acknowledgement renders bogus no-output/exit-zero text',
 ['packages/shell/tool-bash/src/index.ts:514-520'],
 ['rust/apps/web/src/backend.rs:1607-1656','rust/apps/web/src/backend.rs:2273-2278','rust/apps/web/src/backend.rs:2330-2341'],
 'A background start renders exactly `started background job <jobId>`.',
 'The production renderer has no background-kind branch. For the returned `{kind:"background",jobId,cwd}` it emits `(no output)` and, because missing exitCode is not Some(0), appends `[exit code: 0]` through unwrap_or_default.',
 'Start any valid `bash` call with `run_in_background:true`; inspect the model-facing render. Static rendering projection shows `(no output)` plus `[exit code: 0]` instead of the oracle acknowledgement.')
defect('BASH-CWD-PROJECTION','critical','bash cwd ignores the working-directory projection/ensure contract',
 ['packages/shell/tool-bash/src/index.ts:534-535','packages/session/working-directory/src/index.ts:155-189'],
 ['rust/apps/web/src/backend.rs:1708-1714','rust/apps/web/src/backend.rs:2317-2322'],
 'Default cwd is resolved through `ctx.workingDirectory.ensure(agent, signal)`, including workspace-root changes and recovery, before relative workdir resolution.',
 'Production `native_tool_cwd` reads only the immutable session header cwd or backend fallback; no working-directory service/projection is consulted.',
 'Create a session in /tmp/a, append a workspace-root change to /tmp/b, then run `pwd` without workdir. Oracle uses /tmp/b; production remains at header/fallback cwd.',
 'Counted for continuity with fleet44 jobs lane; sibling foreground lane owns the foreground-focused matrix row.')
defect('BASH-ENV-BUILTINS','major','managed DSH_* bash environment is incomplete and incorrect',
 ['packages/shell/shell-env/src/index.ts:101-114','packages/shell/shell-env/src/index.ts:164-200','packages/shell/tool-bash/src/index.ts:536-542'],
 ['rust/apps/web/src/backend.rs:2102-2120','rust/apps/web/src/backend.rs:2353-2371'],
 'Ambient DSH_* values are scrubbed and replaced by `ctx.shellEnv.collect(exec)`: configured DSH_HOME, DSH_SHELL, session id, node executable when applicable, profile/install facts, and registered contributors.',
 'Production manually injects only NO_COLOR/TERM/PAGER/GIT_PAGER/DSH_SHELL/DSH_SESSION_ID and copies host HOME as DSH_HOME; profile/install/node facts and contributors are absent, and configured DSH_HOME is not used.',
 'Run `env | grep ^DSH_ | sort` through production bash and compare with the oracle shellEnv.collect output for the same session/profile.',
 'Counted for continuity with fleet44 jobs lane; sibling foreground lane owns the foreground-focused matrix row.')
defect('BASH-SPILL-LOSS','critical','large output lacks durable complete-output spill paths and is silently truncated/destroyed',
 ['packages/shell/bash-local/src/index.ts:100-106','packages/shell/bash-local/src/index.ts:154-168','packages/shell/tool-bash/src/render.ts:11-15','packages/shell/tool-bash/src/render.ts:97-117','packages/jobs/tool-jobs/src/render.ts:75-84'],
 ['rust/apps/web/src/backend.rs:1658-1704','rust/apps/web/src/backend.rs:2130-2144','rust/apps/web/src/backend.rs:2416-2419','rust/apps/web/src/backend.rs:2438-2440'],
 'Configured per-stream memory bounds are enforced while complete streams are written to spill files; foreground/job results expose spillPath and render truncation/drop notices naming those files.',
 'Production foreground reads only a 32KiB tail, exposes no spillPath, does not render the truncated flag, and deletes both temp files on BashTempFiles drop. Background job sources hard-code spill_path None and their temp files are private/deleted with job state.',
 'Produce >32KiB stdout in foreground and inspect result/render; start the same as a background job, force ring loss or inspect JobView.output.spillPaths. No durable complete-output path is exposed.')
defect('JOBS-OUTPUT-CONCURRENCY','major','job_output is incorrectly marked concurrency-safe despite consuming output cursors/notices',
 ['packages/jobs/tool-jobs/src/index.ts:434-547','packages/jobs/tool-jobs/src/index.ts:549-555'],
 ['rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:679-701'],
 'job_output is not concurrency-safe because reads consume cursor/notice state; only job_list is explicitly concurrency-safe.',
 'Production registers job_output with `is_concurrency_safe: Some(Arc::new(|_| true))`.',
 'Issue two parallel job_output calls with unread output; production permits concurrent consuming reads whereas oracle serializes/nonparallelizes the unsafe tool.')
defect('JOBS-WAITER-LEAK','critical','user-steered/aborted job_output waits leak registry waiter ids and corrupt exactly-once settlement delivery',
 ['packages/jobs/tool-jobs/src/index.ts:476-525','packages/jobs/jobs-local/src/index.ts:512-544','packages/jobs/jobs-local/src/index.ts:619-650'],
 ['rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:837-865','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:1152-1170'],
 'The wait is released through the registry wait/abort path, whose normal cleanup unregisters the waiter. Settlement then reports awaited exactly when a live waiter was released and completion delivery happens exactly once.',
 'Rust polls a pinned registry wait future and drops it when user input wins (the outer abort select can drop it too). Dropping a Rust future does not execute registry.rs:861, so waiter_ids stays populated. Settlement treats the stale waiter as awaited and suppresses completion delivery.',
 'Start a long background job, call `job_output wait:true`, inject user-authored next-step input, then let the job settle without another wait. Oracle removes the waiter; production leaves waiter_ids populated.')
defect('JOBS-ERROR-IDENTITY','major','job errors lose coded identity and kill failure is collapsed to already-finished',
 ['packages/jobs/jobs-local/src/index.ts:412-429','packages/jobs/jobs-local/src/index.ts:500-510','packages/jobs/tool-jobs/src/index.ts:599-612'],
 ['rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:356-405','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:826-854'],
 'Unknown/foreign jobs retain JobError identity such as JOB_NOT_FOUND/JOB_FOREIGN_SESSION; a producer cancel failure propagates and leaves lifecycle state unchanged.',
 'ComposedJobsFacade converts registry errors to bare strings/type_error. Its kill facade maps every non-Requested outcome, including Err, to AlreadyFinished; the tool then reports type_error from the follow-up get rather than the coded oracle failure.',
 'Call job_output/job_kill for an unknown or foreign job, or make the producer cancel hook fail; compare error code/name/outcome with oracle.')
defect('PROC-KILL-ESCALATION','critical','cancel/kill/timeout lacks SIGTERM grace escalation',
 ['packages/subprocess/subprocess/src/types.ts:84-98','packages/subprocess/subprocess-local/src/spawn.ts:340-390'],
 ['rust/apps/web/src/backend.rs:2221-2227','rust/apps/web/src/backend.rs:2398-2408'],
 'Abort starts managed-range termination with SIGTERM, then escalates to SIGKILL after the configured grace period.',
 'Production calls tokio Child::kill/start_kill immediately when cancellation reaches the child. There is no SIGTERM phase or graceMs.',
 'Run a command trapping SIGTERM and writing a cleanup marker, then cancel/timeout it. Oracle runs the trap before escalation; production cannot.')
defect('JOBS-PRODUCTION-NOTICE-WIRING','critical','GPUI production direct composition does not wire jobs prompt or completion-notice delivery',
 ['packages/jobs/tool-jobs/src/index.ts:313-432'],
 ['rust/apps/dsh/src/desktop.rs:182-190','rust/apps/dsh/src/desktop_remote.rs:667-690','rust/apps/web/src/backend.rs:2847-2873','rust/apps/web/src/backend.rs:3108-3115','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:467-503','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:511-630'],
 'tool-jobs installs the system-prompt section, inbox/session observers, and a registry settlement subscription that records exactly-once state and injects/follows up a user message sourced as tool-jobs.',
 'GPUI desktop uses BrowserBackend::open, which directly calls register_tool_jobs_tools. That helper deliberately registers only the three tools; no production direct path installs the prompt section, inbox/session observers, ToolJobsController.handle_event subscription, or deliver_settlement. The backend registry subscription at 2847 only forwards API/UI job events.',
 'In the default GPUI backend start a short background bash job and do not call job_output. Oracle emits a durable tool-jobs completion notice; production has no subscriber that can create one.',
 'The full plugin path has wiring at jobs_factories.rs:511-630, but it is not the GPUI BrowserBackend production path.')
defect('BASH-TIMEOUT-PROMOTION-MISSING','critical','foreground bash timeout is killed instead of promoted to a live background job in GPUI production',
 ['packages/shell/tool-bash/src/index.ts:553-567','packages/shell/tool-bash/src/index.ts:383-397','packages/shell/tool-bash/src/render.ts:77-82'],
 ['rust/apps/web/src/backend.rs:2330-2342','rust/apps/web/src/backend.rs:2384-2419'],
 'When jobs and promotion are composed, every foreground command is registered as a job at start; when the wait expires the command keeps running and a `kind:"promoted"` result carries jobId, timeoutMs, and output so far.',
 'Production registers a job only for explicit run_in_background. Foreground execution is outside the registry; timeout immediately kills it and returns kind foreground/timedOut.',
 'Run foreground `sleep 5` with timeoutMs:100 in the GPUI backend. Oracle returns a promoted live job id; production kills sleep and returns a foreground timeout.',
 'Composed-plugin tests may cover promotion elsewhere, but the production BrowserBackend direct implementation does not use that path.')
defect('JOBS-KILL-LOCKOUT','critical','job_kill normally cannot signal the child because the done future holds the child mutex',
 ['packages/jobs/jobs-local/src/index.ts:500-510','packages/shell/tool-bash/src/background.ts:110-160'],
 ['rust/apps/web/src/backend.rs:2180-2184','rust/apps/web/src/backend.rs:2221-2227','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:770-800'],
 'job_kill invokes the producer cancel hook, which signals the live process before the registry marks stopping/requested.',
 'The done future locks NativeBashJobShared.child across the entire `child.wait().await`. The cancel hook uses try_lock and silently does nothing when the normal wait holds the mutex, yet returns Ok. The registry reports requested/stopping even though no signal was sent, and natural exit is later mislabeled killed.',
 'Start background `exec sleep 30`, let the done future begin waiting, then job_kill it. Oracle terminates promptly; production sleep continues until natural exit because try_lock cannot acquire the mutex.')
defect('PROC-PROCESS-GROUP-ESCAPE','critical','bash descendants escape timeout/cancel/kill because no managed process group/tree exists',
 ['packages/subprocess/subprocess/src/types.ts:84-98','packages/subprocess/subprocess-local/src/spawn.ts:126-151','packages/subprocess/subprocess-local/src/spawn.ts:456-500'],
 ['rust/apps/web/src/backend.rs:2093-2101','rust/apps/web/src/backend.rs:2343-2352','rust/apps/web/src/backend.rs:2398-2408'],
 'The subprocess provider spawns a detached POSIX process group/managed range and signals that range, so shell descendants are terminated with the root.',
 'Production spawns /bin/bash as a plain tokio child with no process_group/pre_exec/setsid or range owner. kill_on_drop/child.kill target only the shell process; children spawned by the command survive.',
 'Run `(sleep 60; echo child-done) & wait`, then timeout or kill the job. Oracle terminates the tree; production at most kills the shell and leaves the descendant behind.')
defect('JOBS-BASH-OUTCOME-DETAIL','major','bash terminal outcome detail omits zero exit codes and signal facts',
 ['packages/shell/tool-bash/src/background.ts:43-64','packages/jobs/tool-jobs/src/render.ts:29-60','packages/jobs/jobs-local/src/index.ts:619-650'],
 ['rust/apps/web/src/backend.rs:2186-2205'],
 'Completed bash jobs carry detail `exit code: <code>` including zero; killed jobs carry `signal: SIGKILL`/similar, with kill reasons merged by the registry.',
 'Production omits detail for zero exit, emits detail only for nonzero exits, and uses generic `killed` with no signal.',
 'Run background `true`, then inspect job_output/job_list. Oracle includes `[status: completed, exit code: 0]`; production has only `[status: completed]`. Kill a job and compare signal detail.')
(ART/'defects.json').write_text(json.dumps(D,indent=2)+'\n')

matrix=[
 {'id':'BG-01','surface':'run_in_background schema advertisement and output schema','status':'fail','classification':'residual','defect':'BASH-SCHEMA-BACKGROUND','oracle':'tool-bash/src/index.ts:414-512','rust':'backend.rs:2257-2282'},
 {'id':'BG-02','surface':'background start acknowledgement','status':'fail','classification':'residual','defect':'BASH-BG-ACK-TEXT','oracle':'tool-bash/src/index.ts:514-520','rust':'backend.rs:1607-1656,2330-2341'},
 {'id':'BG-03','surface':'job registration, owner, output pump, durable registered/settled records','status':'pass-static-with-residuals','classification':'partial-pass','oracle':'jobs-local/src/index.ts:514-700','rust':'backend.rs:2147-2255; registry.rs:514-700','notes':'Core registry/pump path is present; outcome/kill/notice defects remain separate.'},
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
(ART/'matrix.json').write_text(json.dumps({'generated_at':now,'matrix':matrix,'status_counts':{'fail':14,'pass-static-with-residuals':2}},indent=2)+'\n')

summary='All 14 fleet44 bash/jobs lifecycle defects remain residual at exact candidate 94dca89161d346718661593dcac0d0b06be36273. The behavior-owning production files are byte-identical to fleet44 central26c6; central028/wave26 visual parity changes touched ui-jobs presentation, not the GPUI BrowserBackend bash/jobs lifecycle implementation. Static exact-candidate comparison remains decisive: schema/ack mismatch, no production completion-notice/prompt wiring, no foreground timeout promotion, job_output unsafe concurrency, waiter leaks, error identity loss, kill mutex lockout, no SIGTERM escalation or process-group/tree termination, missing spill paths, and wrong terminal outcome detail. Runtime was not launched; no runtime lock was acquired.'
result={
 'lane':'bash-jobs-lifecycle-residual','status':'fail','generated_at':now,'central_commit':commit,'candidate_commit':commit,'fleet44_central_commit':old,'oracle_commit':oracle_commit,'binary_built_at':'','binary_manifest_built_at':'2026-11-29T06:01:22.763363+00:00','runtime_status':'not-run/static-only: production behavior-owning source files are byte-identical to fleet44 and the static oracle mismatch is independently decisive. Manifest candidate and sha256/size matched, but no dsh/dsh-gpui process was launched and /tmp/dsh45-runtime-lock was never acquired.',
 'defect_count':len(D),'classification_counts':{'residual':len(D),'new':0,'fixed':0,'stale':0},'matrix_status_counts':{'fail':14,'pass-static-with-residuals':2},'summary':summary,
 'artifact_dir':str(ART),'matrix_file':'matrix.json','defects_file':'defects.json'
}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')
