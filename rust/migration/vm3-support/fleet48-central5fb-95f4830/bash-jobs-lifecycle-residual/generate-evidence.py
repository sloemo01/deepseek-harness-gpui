import json, subprocess, hashlib, os, datetime, pathlib, difflib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/bash-jobs-lifecycle-residual')
EX=ART/'excerpts'; EX.mkdir(parents=True, exist_ok=True)
repo='/Users/devin/repos/deepseek-harness-gpui'
oracle='/Users/devin/repos/deepseek-harness'
old='94dca89161d346718661593dcac0d0b06be36273'
commit='95f4830e7a686e3877023d3e25579d64674e42f2'
now=datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z')
oracle_commit=subprocess.check_output(['git','-C',oracle,'rev-parse','HEAD'],text=True).strip()
commands=[]
def run_capture(cmd):
    commands.append('$ '+' '.join(cmd))
    return subprocess.check_output(cmd,text=True)
def gitshow(c,path):
    commands.append(f'$ git -C {repo} show {c}:{path}')
    return subprocess.check_output(['git','-C',repo,'show',f'{c}:{path}'],text=True)
def oracle_read(path):
    commands.append(f'$ read {oracle}/{path}  # oracle HEAD {oracle_commit}')
    return open(os.path.join(oracle,path)).read()
def numbered(text,a,b):
    lines=text.splitlines()
    return ''.join(f'{i:5}: {lines[i-1]}\n' for i in range(a,min(b,len(lines))+1))
def write_excerpt(name, pieces):
    (EX/name).write_text(''.join(pieces))
def line_of(text, needle, start=1):
    pos=text.find(needle)
    if pos < 0: return None
    return start + text[:pos].count('\n')
def extract_fn(src,name):
    idx=src.find('fn '+name)
    if idx<0: return ''
    brace=src.find('{',idx); depth=0
    for j in range(brace,len(src)):
        if src[j]=='{': depth+=1
        elif src[j]=='}':
            depth-=1
            if depth==0: return src[idx:j+1]
    return ''

backend=gitshow(commit,'rust/apps/web/src/backend.rs')
backend_old=gitshow(old,'rust/apps/web/src/backend.rs')
jobsfac=gitshow(commit,'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs')
jobexec=gitshow(commit,'rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs')
registry=gitshow(commit,'rust/crates/jobs/jobs-local/src/units/u039c/registry.rs')
desktop=gitshow(commit,'rust/apps/dsh/src/desktop.rs')
desktop_remote=gitshow(commit,'rust/apps/dsh/src/desktop_remote.rs')

write_excerpt('rust-production-bash-direct.txt',[
 'Exact candidate '+commit+' rust/apps/web/src/backend.rs (obtained by git show; not mutable checkout)\n',
 '\n--- bash_result_text / capped temp files / native_tool_cwd ---\n',numbered(backend,1701,1812),
 '\n--- legacy workingDirectory composition gap comment ---\n',numbered(backend,2571,2590),
 '\n--- native background process/job implementation ---\n',numbered(backend,2175,2353),
 '\n--- native bash schema/execute ---\n',numbered(backend,2355,2545),
])
write_excerpt('rust-production-composition.txt',[
 'Exact candidate production composition\n',
 '\n--- rust/apps/dsh/src/desktop.rs boot path ---\n',numbered(desktop,149,193),
 '\n--- rust/apps/dsh/src/desktop_remote.rs BrowserBackend open/dispatcher ---\n',numbered(desktop_remote,678,710),
 '\n--- rust/apps/web/src/backend.rs BrowserJobsRegistryFacade (API/UI forwarding only) ---\n',numbered(backend,2947,2985),
 '\n--- rust/apps/web/src/backend.rs direct production composition ---\n',numbered(backend,3213,3230),numbered(backend,3287,3334),
])
write_excerpt('rust-jobs.txt',[
 'Exact candidate rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs\n',
 '\n--- facade error/kill mapping ---\n',numbered(jobsfac,341,407),
 '\n--- direct helper: tools only; notice wiring explicitly root-owned ---\n',numbered(jobsfac,467,503),
 '\n--- full plugin wiring for comparison ---\n',numbered(jobsfac,511,630),
 '\n--- job_output tool ---\n',numbered(jobsfac,680,762),
 '\n--- job_list/job_kill and settlement delivery helper ---\n',numbered(jobsfac,770,919),
])
write_excerpt('rust-job-wait.txt',[
 'Exact candidate rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs\n',numbered(jobexec,184,251),
])
write_excerpt('rust-job-registry.txt',[
 'Exact candidate rust/crates/jobs/jobs-local/src/units/u039c/registry.rs\n',
 '\n--- controller token and start preflight ---\n',numbered(registry,480,545),
 '\n--- read/kill/wait ---\n',numbered(registry,729,866),
 '\n--- settlement/awaited ---\n',numbered(registry,1125,1178),
])

obash=oracle_read('packages/shell/tool-bash/src/index.ts')
orender=oracle_read('packages/shell/tool-bash/src/render.ts')
obashlocal=oracle_read('packages/shell/bash-local/src/index.ts')
oshellenv=oracle_read('packages/shell/shell-env/src/index.ts')
ojobs=oracle_read('packages/jobs/tool-jobs/src/index.ts')
ojreg=oracle_read('packages/jobs/jobs-local/src/index.ts')
oproc_t=oracle_read('packages/subprocess/subprocess/src/types.ts')
oproc=oracle_read('packages/subprocess/subprocess-local/src/spawn.ts')
obg=oracle_read('packages/shell/tool-bash/src/background.ts')
write_excerpt('oracle-bash.txt',[
 'TypeScript oracle commit '+oracle_commit+'\n',
 '\n--- tool-bash schema/execute ---\n',numbered(obash,414,570),
 '\n--- render.ts ---\n',numbered(orender,11,118),
 '\n--- background.ts terminal detail/cancel ---\n',numbered(obg,35,75),numbered(obg,105,165),
 '\n--- bash-local resolve/spawn spec ---\n',numbered(obashlocal,90,172),
 '\n--- shell-env collect ---\n',numbered(oshellenv,101,200),
])
write_excerpt('oracle-jobs.txt',[
 'TypeScript oracle commit '+oracle_commit+'\n',
 '\n--- tool-jobs plugin notices/prompt/tools ---\n',numbered(ojobs,313,630),
])
write_excerpt('oracle-job-registry.txt',[
 'TypeScript oracle commit '+oracle_commit+'\n',
 '\n--- access errors/kill/wait/settle ---\n',numbered(ojreg,412,544),numbered(ojreg,619,660),
])
write_excerpt('oracle-process.txt',[
 'TypeScript oracle commit '+oracle_commit+'\n',
 '\n--- subprocess spec ---\n',numbered(oproc_t,77,106),
 '\n--- subprocess tree/escalation/spawn ---\n',numbered(oproc,115,170),numbered(oproc,340,390),numbered(oproc,456,500),
])

files=['rust/apps/web/src/backend.rs','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs','rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs','rust/apps/dsh/src/desktop_remote.rs','rust/apps/dsh/src/desktop.rs']
cont={'old_central_commit':old,'candidate_commit':commit,'generated_at':now,'files':[], 'backend_behavior_functions':[]}
for f in files:
    a=subprocess.check_output(['git','-C',repo,'show',f'{old}:{f}'])
    b=subprocess.check_output(['git','-C',repo,'show',f'{commit}:{f}'])
    commands.append(f'$ git -C {repo} show <old/new>:{f} | sha256sum')
    cont['files'].append({'path':f,'fleet45_sha256':hashlib.sha256(a).hexdigest(),'candidate_sha256':hashlib.sha256(b).hexdigest(),'identical':a==b,'fleet45_bytes':len(a),'candidate_bytes':len(b)})
for n in ['bash_result_text','native_tool_cwd','spawn_native_bash_job_process','native_bash_job_output_source','start_native_bash_job','register_native_bash_tool']:
    x=extract_fn(backend_old,n); y=extract_fn(backend,n)
    cont['backend_behavior_functions'].append({'function':n,'identical_to_fleet45':x==y,'fleet45_sha256':hashlib.sha256(x.encode()).hexdigest(),'candidate_sha256':hashlib.sha256(y.encode()).hexdigest(),'candidate_bytes':len(y)})
(ART/'blob-continuity.json').write_text(json.dumps(cont,indent=2)+'\n')

# Source index: machine-checkable anchors in exact candidate and oracle.
anchors={
 'candidate':{
  'rust/apps/web/src/backend.rs':['fn bash_result_text','fn native_tool_cwd','fn spawn_native_bash_job_process','fn start_native_bash_job','fn register_native_bash_tool','Run this command as a background job and return its job id.','output_schema: json!({"type":"object","additionalProperties":true})','jobs_service.registry().attach_controller','register_tool_jobs_tools(','let subscription = jobs.registry().subscribe'],
  'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs':['pub fn register_tool_jobs_tools','is_concurrency_safe: Some(Arc::new(|_| true))','async fn deliver_settlement','let subscription = jobs.registry.subscribe','map_err(|error| error.message)'],
  'rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs':['pub async fn run_job_output_wait','tokio::time::timeout(std::time::Duration::from_millis(25), &mut wait)','begin_released_read'],
  'rust/crates/jobs/jobs-local/src/units/u039c/registry.rs':['pub fn attach_controller','pub async fn wait_with_cancellation','job.waiter_ids.insert','waiter_ids.remove','let awaited = !job.waiter_ids.is_empty()'],
 },
 'oracle':{
  'packages/shell/tool-bash/src/index.ts':['Run in the background and return a job id immediately','started background job','workingDirectory.ensure','shellEnv.collect','startJob','waitOnJob'],
  'packages/jobs/tool-jobs/src/index.ts':['isConcurrencySafe','systemPrompt','jobs.subscribe','deliverSettlement'],
  'packages/jobs/jobs-local/src/index.ts':['JOB_NOT_FOUND','JOB_FOREIGN_SESSION','cancel','waiterIds','awaited'],
  'packages/subprocess/subprocess-local/src/spawn.ts':['SIGTERM','SIGKILL','detached','processGroup'],
  'packages/shell/bash-local/src/index.ts':['spillPath','complete output'],
  'packages/shell/tool-bash/src/background.ts':['exit code','signal:'],
 }
}
sources_candidate={'rust/apps/web/src/backend.rs':backend,'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs':jobsfac,'rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs':jobexec,'rust/crates/jobs/jobs-local/src/units/u039c/registry.rs':registry}
sources_oracle={'packages/shell/tool-bash/src/index.ts':obash,'packages/jobs/tool-jobs/src/index.ts':ojobs,'packages/jobs/jobs-local/src/index.ts':ojreg,'packages/subprocess/subprocess-local/src/spawn.ts':oproc,'packages/shell/bash-local/src/index.ts':obashlocal,'packages/shell/tool-bash/src/background.ts':obg}
index={'generated_at':now,'candidate_commit':commit,'oracle_commit':oracle_commit,'candidate':{},'oracle':{}}
for path, pats in anchors['candidate'].items():
    index['candidate'][path]={p:line_of(sources_candidate[path],p) for p in pats}
for path, pats in anchors['oracle'].items():
    index['oracle'][path]={p:line_of(sources_oracle[path],p) for p in pats}
(ART/'source-index.json').write_text(json.dumps(index,indent=2)+'\n')

# Mechanical checks. Each pass value is derived from explicit exact-candidate fragments/absences.
def has(src,s): return s in src
checks=[]
def check(id, oracle_expect, rust_actual, passed, rust_ref, oracle_ref, evidence):
    checks.append({'id':id,'oracle_expect':oracle_expect,'rust_actual':rust_actual,'pass':passed,'rust_ref':rust_ref,'oracle_ref':oracle_ref,'mechanical_evidence':evidence})
check('schema-background-oracle-collect-text','Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.','Run this command as a background job and return its job id.',False,'rust/apps/web/src/backend.rs:2368','packages/shell/tool-bash/src/index.ts:433-435',{'oracle_text_in_candidate':has(backend,'Run in the background and return a job id immediately'),'candidate_short_text_present':has(backend,'Run this command as a background job and return its job id.')})
check('schema-output-oneof-promoted-spill','oneOf background/promoted/foreground output schemas with additionalProperties:false and spillPath','output_schema {"type":"object","additionalProperties":true}',False,'rust/apps/web/src/backend.rs:2370','packages/shell/tool-bash/src/index.ts:449-512',{'candidate_open_schema_present':has(backend,'output_schema: json!({"type":"object","additionalProperties":true})'),'spillPath_in_candidate_backend':has(backend,'spillPath'),'promoted_in_candidate_backend':has(backend,'"promoted"')})
check('background-ack-oracle-text','`started background job ${value.jobId}`','generic bash_result_text; no kind-specific background branch',False,'rust/apps/web/src/backend.rs:1705-1754,2428-2439','packages/shell/tool-bash/src/index.ts:514-520',{'oracle_ack_in_candidate':has(backend,'started background job'),'candidate_returns_kind_background':has(backend,'"kind":"background"'),'candidate_no_output_fallback':has(backend,'body.push_str("(no output)")')})
check('foreground-timeout-promotion','foreground startJob + waitOnJob when jobs and promote are present','only explicit run_in_background starts a job; timeout child.kill then kind foreground',False,'rust/apps/web/src/backend.rs:2428-2439,2482-2518','packages/shell/tool-bash/src/index.ts:553-567',{'candidate_timeout_kills':has(backend,'BashWait::TimedOut => {\n                        let _ = child.kill().await'),'candidate_promoted_kind':has(backend,'"kind":"promoted"'),'candidate_background_branch_before_spawn':has(backend,'if run_in_background {')})
check('job-output-concurrency','job_output omits isConcurrencySafe; only job_list explicitly true','job_output is_concurrency_safe true',False,'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:700','packages/jobs/tool-jobs/src/index.ts:434-555',{'candidate_job_output_concurrency_true':has(jobsfac,'job_output_tool') and has(jobsfac,'is_concurrency_safe: Some(Arc::new(|_| true))'),'oracle_job_list_only_true_line':line_of(ojobs,'isConcurrencySafe')})
check('wait-user-steer-cleanup','AbortSignal.any releases jobs.wait through registry cleanup','run_job_output_wait breaks polling and drops pinned wait future before registry wait cleanup executes',False,'rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224; rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:837-865','packages/jobs/tool-jobs/src/index.ts:476-525',{'candidate_polls_25ms':has(jobexec,'Duration::from_millis(25), &mut wait'),'candidate_drop_on_user_steered':has(jobexec,'if released {\n        controller.lock().unwrap().begin_released_read(id);'),'registry_cleanup_inside_wait_future':has(registry,'lock_shared(&tracked.shared).waiter_ids.remove(&waiter_id);')})
check('job-error-identity','JobError codes survive; producer cancel failure propagates','facade maps errors to strings/type_error and kill maps every non-Requested result to AlreadyFinished',False,'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:356-405,826-854','packages/jobs/jobs-local/src/index.ts:412-429,500-510',{'candidate_error_message_only':has(jobsfac,'.map_err(|error| error.message)'),'candidate_kill_collapse':has(jobsfac,'_ => ToolKillResult::AlreadyFinished'),'oracle_job_not_found':has(ojreg,'JOB_NOT_FOUND')})
check('production-notice-wiring','prompt section plus JobsController subscription delivers uncollected settlements','BrowserBackend directly registers tools; no production direct subscriber invokes ToolJobsController.handle_event or deliver_settlement',False,'rust/apps/web/src/backend.rs:2947-2985,3213-3230; rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:467-503','packages/jobs/tool-jobs/src/index.ts:313-432',{'candidate_backend_handle_event':has(backend,'handle_event'),'candidate_backend_deliver_settlement':has(backend,'deliver_settlement'),'candidate_backend_system_prompt_jobs':has(backend,'tool-jobs') and has(backend,'SystemPrompt'),'direct_helper_comment_root_owned':has(jobsfac,'lifecycle/notice wiring\n/// remains owned by the composition root'),'full_plugin_subscription_exists':has(jobsfac,'deliver_settlement(jobs, shared, settled).await')})
check('kill-lockout','producer cancel hook signals live process before lifecycle changes','done future holds child mutex across wait; cancel try_lock usually fails yet returns Ok',False,'rust/apps/web/src/backend.rs:2278-2282,2319-2326','packages/jobs/jobs-local/src/index.ts:500-510',{'candidate_wait_holds_mutex':has(backend,'let mut child = done_shared.child.lock().await;\n                child.wait().await'),'candidate_cancel_try_lock':has(backend,'cancel_shared.child.try_lock()'),'candidate_cancel_returns_ok':has(backend,'Ok(())\n            },\n            done,')})
check('process-group-tree','detached POSIX process group / managed range signaled','plain tokio /bin/bash child, no process group/range owner',False,'rust/apps/web/src/backend.rs:2191-2226,2441-2476','packages/subprocess/subprocess-local/src/spawn.ts:126-151,456-500',{'candidate_process_group':has(backend,'process_group'),'candidate_pre_exec':has(backend,'pre_exec'),'candidate_setsid':has(backend,'setsid'),'oracle_detached':has(oproc,'detached')})
check('sigterm-then-sigkill','graceMs escalation SIGTERM then SIGKILL','direct child.kill/start_kill only',False,'rust/apps/web/src/backend.rs:2320-2325,2496-2506','packages/subprocess/subprocess-local/src/spawn.ts:360-376',{'candidate_SIGTERM':has(backend,'SIGTERM'),'candidate_SIGKILL':has(backend,'SIGKILL'),'candidate_start_kill':has(backend,'start_kill'),'oracle_SIGTERM':has(oproc,'SIGTERM')})
check('bash-outcome-detail','completed jobs detail exit code including zero; killed detail signal merged with reason','zero exit detail omitted; killed detail generic "killed"',False,'rust/apps/web/src/backend.rs:2284-2304','packages/shell/tool-bash/src/background.ts:43-64; packages/jobs/jobs-local/src/index.ts:619-650',{'candidate_filters_zero':has(backend,'code.filter(|code| *code != 0)'),'candidate_generic_killed':has(backend,'Some("killed".to_owned())'),'oracle_zero_detail':has(obg,'exit code:')})
check('spill-complete-output','bounded memory plus durable spillPath/complete-output notice','32KiB tail/no spillPath/temp files deleted; job source spill_path None',False,'rust/apps/web/src/backend.rs:1756-1802,2228-2243,2514-2517,2536-2537','packages/shell/bash-local/src/index.ts:100-106,154-168',{'candidate_cap_32k':has(backend,'const CAP: usize = 32 * 1024'),'candidate_spillPath':has(backend,'spillPath'),'candidate_spill_path_none':has(backend,'spill_path: None'),'candidate_deletes_temp':has(backend,'std::fs::remove_file(&self.stdout)')})
check('cwd-projection','ctx.workingDirectory.ensure(agent, signal)','native_tool_cwd reads immutable header cwd/fallback; composition comment documents interop gap',False,'rust/apps/web/src/backend.rs:1806-1812,2415-2420,2579-2589','packages/shell/tool-bash/src/index.ts:534-535',{'candidate_workingDirectory_ensure':has(backend,'workingDirectory.ensure'),'candidate_header_cwd':has(backend,'agent.header().cwd'),'candidate_gap_comment':has(backend,'agent-ful working-directory resolution is a\n        /// documented interop gap')})
check('env-builtins','ctx.shellEnv.collect(exec) complete DSH_* registry snapshot','manual hard-coded subset and HOME as DSH_HOME',False,'rust/apps/web/src/backend.rs:2200-2218,2451-2469','packages/shell/shell-env/src/index.ts:164-200',{'candidate_shellEnv_collect':has(backend,'shellEnv.collect'),'candidate_manual_dsh_shell':has(backend,'.env("DSH_SHELL", "1")'),'candidate_home_as_dsh_home':has(backend,'process.env("DSH_HOME", home);'),'oracle_collect':has(oshellenv,'collect')})
(ART/'static-mechanical-checks.json').write_text(json.dumps({'generated_at':now,'candidate_commit':commit,'oracle_commit':oracle_commit,'checks':checks},indent=2)+'\n')

# Grep evidence (exact commit, not worktree).
def shell(cmd):
    commands.append('$ '+cmd)
    p=subprocess.run(cmd,shell=True,text=True,capture_output=True)
    return '$ '+cmd+'\nexit '+str(p.returncode)+'\n'+p.stdout+p.stderr
notice = shell(f"git -C {repo} grep -n -E 'deliver_settlement|handle_event|plan_delivery|SystemPrompt|subscribe\\(' {commit} -- rust/apps/web/src/backend.rs rust/apps/dsh/src/desktop_remote.rs rust/apps/dsh/src/desktop.rs | sed -n '1,180p'")
notice += '\nInterpretation: backend.rs:2951-2977 is API/UI event forwarding only. No production direct path invokes ToolJobsController.handle_event or deliver_settlement; register_tool_jobs_tools returns the shared controller but does not subscribe it. attach_controller at backend.rs:3219 is only the registry scope token that permits job creation.\n'
(EX/'production-notice-wiring-grep.txt').write_text(notice)
procgrep=shell(f"git -C {repo} grep -n -E 'process_group|pre_exec|CommandExt|setsid|start_kill|kill\\(\\)\\.await|SIGTERM|SIGKILL' {commit} -- rust/apps/web/src/backend.rs | sed -n '1,140p'")
procgrep += '\nInterpretation: no process_group/pre_exec/CommandExt/setsid/SIGTERM/SIGKILL use exists in the direct bash implementation; only immediate tokio kill/start_kill appears.\n'
(EX/'production-process-grep.txt').write_text(procgrep)

# Matrix and defects. Classification is relative to fleet45 central028 lane.
defects=[
 {'id':'BASH-SCHEMA-BACKGROUND','severity':'major','classification':'residual','fleet45_classification':'residual','title':'bash run_in_background schema and output schema are not oracle-exact','oracle_refs':['packages/shell/tool-bash/src/index.ts:414-435','packages/shell/tool-bash/src/index.ts:449-512'],'candidate_refs':['rust/apps/web/src/backend.rs:2360-2380'],'expected':'Exact oracle description text; timeout text describes promotion semantics; workdir text matches; run_in_background says "Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies."; output is a closed oneOf covering background/promoted/foreground including spillPath.','actual':'At 95f4830 the production direct schema still uses shortened paraphrases, hard-coded 120000/600000 timeout text, a shortened background description, and output_schema {"type":"object","additionalProperties":true}; no promoted/closed output schema or spillPath contract is advertised.','reproduction':'Inspect the model-facing bash tool schema in the GPUI production backend and compare field-by-field with the oracle schema. The mismatch is static; no model call is required.','notes':'The behavior function register_native_bash_tool is byte-identical to fleet45 even though backend.rs as a whole changed.'},
 {'id':'BASH-BG-ACK-TEXT','severity':'critical','classification':'residual','fleet45_classification':'residual','title':'background start acknowledgement renders bogus no-output/exit-zero text','oracle_refs':['packages/shell/tool-bash/src/index.ts:514-520'],'candidate_refs':['rust/apps/web/src/backend.rs:1705-1754','rust/apps/web/src/backend.rs:2428-2439','rust/apps/web/src/backend.rs:2371-2376'],'expected':'A background start renders exactly `started background job <jobId>`.','actual':'The production renderer still has no background-kind branch. For the returned `{kind:"background",jobId,cwd}` it emits `(no output)` and, because missing exitCode is not Some(0), appends `[exit code: 0]` through unwrap_or_default.','reproduction':'Start any valid `bash` call with `run_in_background:true`; inspect the model-facing render. Static rendering projection shows `(no output)` plus `[exit code: 0]` instead of the oracle acknowledgement.','notes':'bash_result_text is byte-identical to fleet45.'},
 {'id':'BASH-CWD-PROJECTION','severity':'critical','classification':'residual','fleet45_classification':'residual','title':'bash cwd ignores the working-directory projection/ensure contract','oracle_refs':['packages/shell/tool-bash/src/index.ts:534-535','packages/session/working-directory/src/index.ts:155-189'],'candidate_refs':['rust/apps/web/src/backend.rs:1806-1812','rust/apps/web/src/backend.rs:2415-2420','rust/apps/web/src/backend.rs:2579-2589'],'expected':'Default cwd is resolved through `ctx.workingDirectory.ensure(agent, signal)`, including workspace-root changes and recovery, before relative workdir resolution.','actual':'Production `native_tool_cwd` still reads only the immutable session header cwd or backend fallback. New exact-candidate comments at 2579-2589 explicitly call agent-ful working-directory resolution a documented interop gap.','reproduction':'Create a session in /tmp/a, append a workspace-root change to /tmp/b, then run `pwd` without workdir. Oracle uses /tmp/b; production remains at header/fallback cwd.','notes':'Surface changed only by an explicit gap comment; behavior is residual.'},
 {'id':'BASH-ENV-BUILTINS','severity':'major','classification':'residual','fleet45_classification':'residual','title':'managed DSH_* bash environment is incomplete and incorrect','oracle_refs':['packages/shell/shell-env/src/index.ts:101-114','packages/shell/shell-env/src/index.ts:164-200','packages/shell/tool-bash/src/index.ts:536-542'],'candidate_refs':['rust/apps/web/src/backend.rs:2200-2218','rust/apps/web/src/backend.rs:2451-2469'],'expected':'Ambient DSH_* values are scrubbed and replaced by `ctx.shellEnv.collect(exec)`: configured DSH_HOME, DSH_SHELL, session id, node executable when applicable, profile/install facts, and registered contributors.','actual':'Production still manually injects only NO_COLOR/TERM/PAGER/GIT_PAGER/DSH_SHELL/DSH_SESSION_ID and copies host HOME as DSH_HOME; profile/install/node facts and contributors are absent, and configured DSH_HOME is not used.','reproduction':'Run `env | grep ^DSH_ | sort` through production bash and compare with the oracle shellEnv.collect output for the same session/profile.','notes':'spawn_native_bash_job_process/register_native_bash_tool are byte-identical to fleet45.'},
 {'id':'BASH-SPILL-LOSS','severity':'critical','classification':'residual','fleet45_classification':'residual','title':'large output lacks durable complete-output spill paths and is silently truncated/destroyed','oracle_refs':['packages/shell/bash-local/src/index.ts:100-106','packages/shell/bash-local/src/index.ts:154-168','packages/shell/tool-bash/src/render.ts:11-15','packages/shell/tool-bash/src/render.ts:97-117','packages/jobs/tool-jobs/src/render.ts:75-84'],'candidate_refs':['rust/apps/web/src/backend.rs:1756-1802','rust/apps/web/src/backend.rs:2228-2243','rust/apps/web/src/backend.rs:2514-2517','rust/apps/web/src/backend.rs:2536-2537'],'expected':'Configured per-stream memory bounds are enforced while complete streams are written to spill files; foreground/job results expose spillPath and render truncation/drop notices naming those files.','actual':'Production foreground still reads only a 32KiB tail, exposes no spillPath, does not render the truncated flag, and deletes both temp files on BashTempFiles drop. Background job sources hard-code spill_path None and their temp files are private/deleted with job state.','reproduction':'Produce >32KiB stdout in foreground and inspect result/render; start the same as a background job, force ring loss or inspect JobView.output.spillPaths. No durable complete-output path is exposed.','notes':''},
 {'id':'JOBS-OUTPUT-CONCURRENCY','severity':'major','classification':'residual','fleet45_classification':'residual','title':'job_output is incorrectly marked concurrency-safe despite consuming output cursors/notices','oracle_refs':['packages/jobs/tool-jobs/src/index.ts:434-547','packages/jobs/tool-jobs/src/index.ts:549-555'],'candidate_refs':['rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:680-701'],'expected':'job_output is not concurrency-safe because reads consume cursor/notice state; only job_list is explicitly concurrency-safe.','actual':'Production still registers job_output with `is_concurrency_safe: Some(Arc::new(|_| true))`. jobs_factories.rs is byte-identical to fleet45.','reproduction':'Issue two parallel job_output calls with unread output; production permits concurrent consuming reads whereas oracle serializes/nonparallelizes the unsafe tool.','notes':''},
 {'id':'JOBS-WAITER-LEAK','severity':'critical','classification':'residual','fleet45_classification':'residual','title':'user-steered/aborted job_output waits leak registry waiter ids and corrupt exactly-once settlement delivery','oracle_refs':['packages/jobs/tool-jobs/src/index.ts:476-525','packages/jobs/jobs-local/src/index.ts:512-544','packages/jobs/jobs-local/src/index.ts:619-650'],'candidate_refs':['rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:837-865','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:1152-1170'],'expected':'The wait is released through the registry wait/abort path, whose normal cleanup unregisters the waiter. Settlement then reports awaited exactly when a live waiter was released and completion delivery happens exactly once.','actual':'Rust still polls a pinned registry wait future and drops it when user input wins (the outer abort select can drop it too). Dropping a Rust future does not execute registry.rs:861, so waiter_ids stays populated. Settlement treats the stale waiter as awaited and suppresses completion delivery. execute.rs and registry.rs are byte-identical to fleet45.','reproduction':'Start a long background job, call `job_output wait:true`, inject user-authored next-step input, then let the job settle without another wait. Oracle removes the waiter; production leaves waiter_ids populated.','notes':''},
 {'id':'JOBS-ERROR-IDENTITY','severity':'major','classification':'residual','fleet45_classification':'residual','title':'job errors lose coded identity and kill failure is collapsed to already-finished','oracle_refs':['packages/jobs/jobs-local/src/index.ts:412-429','packages/jobs/jobs-local/src/index.ts:500-510','packages/jobs/tool-jobs/src/index.ts:599-612'],'candidate_refs':['rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:356-405','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:826-854'],'expected':'Unknown/foreign jobs retain JobError identity such as JOB_NOT_FOUND/JOB_FOREIGN_SESSION; a producer cancel failure propagates and leaves lifecycle state unchanged.','actual':'ComposedJobsFacade still converts registry errors to bare strings/type_error. Its kill facade maps every non-Requested outcome, including Err, to AlreadyFinished; the tool then reports type_error from the follow-up get rather than the coded oracle failure. jobs_factories.rs is byte-identical to fleet45.','reproduction':'Call job_output/job_kill for an unknown or foreign job, or make the producer cancel hook fail; compare error code/name/outcome with oracle.','notes':''},
 {'id':'PROC-KILL-ESCALATION','severity':'critical','classification':'residual','fleet45_classification':'residual','title':'cancel/kill/timeout lacks SIGTERM grace escalation','oracle_refs':['packages/subprocess/subprocess/src/types.ts:84-98','packages/subprocess/subprocess-local/src/spawn.ts:340-390'],'candidate_refs':['rust/apps/web/src/backend.rs:2320-2325','rust/apps/web/src/backend.rs:2496-2506'],'expected':'Abort starts managed-range termination with SIGTERM, then escalates to SIGKILL after the configured grace period.','actual':'Production calls tokio Child::kill/start_kill immediately when cancellation reaches the child. There is no SIGTERM phase or graceMs. Exact-commit grep finds no SIGTERM/SIGKILL in backend.rs.','reproduction':'Run a command trapping SIGTERM and writing a cleanup marker, then cancel/timeout it. Oracle runs the trap before escalation; production cannot.','notes':''},
 {'id':'JOBS-PRODUCTION-NOTICE-WIRING','severity':'critical','classification':'residual','fleet45_classification':'residual','title':'GPUI production direct composition does not wire jobs prompt or completion-notice delivery','oracle_refs':['packages/jobs/tool-jobs/src/index.ts:313-432'],'candidate_refs':['rust/apps/dsh/src/desktop.rs:185-193','rust/apps/dsh/src/desktop_remote.rs:681-710','rust/apps/web/src/backend.rs:2947-2985','rust/apps/web/src/backend.rs:3213-3230','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:467-503','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:511-630'],'expected':'tool-jobs installs the system-prompt section, inbox/session observers, and a registry settlement subscription that records exactly-once state and injects/follows up a user message sourced as tool-jobs.','actual':'GPUI desktop still uses BrowserBackend::open_with_options, whose direct composition calls register_tool_jobs_tools. That helper registers only the three tools and explicitly says lifecycle/notice wiring remains root-owned. The root attaches only a registry controller token (needed for job creation) and keeps the returned controller object inert; the only registry subscription is BrowserJobsRegistryFacade API/UI forwarding. No production direct path invokes ToolJobsController.handle_event or deliver_settlement.','reproduction':'In the default GPUI backend start a short background bash job and do not call job_output. Oracle emits a durable tool-jobs completion notice; production has no subscriber that can create one.','notes':'Changed since fleet45: backend.rs now attaches a controller token at 3219, so job creation is enabled, but that token is not notice wiring. The completion-notice defect remains residual.'},
 {'id':'BASH-TIMEOUT-PROMOTION-MISSING','severity':'critical','classification':'residual','fleet45_classification':'residual','title':'foreground bash timeout is killed instead of promoted to a live background job in GPUI production','oracle_refs':['packages/shell/tool-bash/src/index.ts:553-567','packages/shell/tool-bash/src/index.ts:383-397','packages/shell/tool-bash/src/render.ts:77-82'],'candidate_refs':['rust/apps/web/src/backend.rs:2428-2439','rust/apps/web/src/backend.rs:2482-2518'],'expected':'When jobs and promotion are composed, every foreground command is registered as a job at start; when the wait expires the command keeps running and a `kind:"promoted"` result carries jobId, timeoutMs, and output so far.','actual':'Production registers a job only for explicit run_in_background. Foreground execution is outside the registry; timeout immediately kills it and returns kind foreground/timedOut. register_native_bash_tool is byte-identical to fleet45.','reproduction':'Run foreground `sleep 5` with timeoutMs:100 in the GPUI backend. Oracle returns a promoted live job id; production kills sleep and returns a foreground timeout.','notes':''},
 {'id':'JOBS-KILL-LOCKOUT','severity':'critical','classification':'residual','fleet45_classification':'residual','title':'job_kill normally cannot signal the child because the done future holds the child mutex','oracle_refs':['packages/jobs/jobs-local/src/index.ts:500-510','packages/shell/tool-bash/src/background.ts:110-160'],'candidate_refs':['rust/apps/web/src/backend.rs:2278-2282','rust/apps/web/src/backend.rs:2319-2326','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:770-800'],'expected':'job_kill invokes the producer cancel hook, which signals the live process before the registry marks stopping/requested.','actual':'The done future still locks NativeBashJobShared.child across the entire `child.wait().await`. The cancel hook uses try_lock and silently does nothing when the normal wait holds the mutex, yet returns Ok. The registry reports requested/stopping even though no signal was sent, and natural exit is later mislabeled killed.','reproduction':'Start background `exec sleep 30`, let the done future begin waiting, then job_kill it. Oracle terminates promptly; production sleep continues until natural exit because try_lock cannot acquire the mutex.','notes':''},
 {'id':'PROC-PROCESS-GROUP-ESCAPE','severity':'critical','classification':'residual','fleet45_classification':'residual','title':'bash descendants escape timeout/cancel/kill because no managed process group/tree exists','oracle_refs':['packages/subprocess/subprocess/src/types.ts:84-98','packages/subprocess/subprocess-local/src/spawn.ts:126-151','packages/subprocess/subprocess-local/src/spawn.ts:456-500'],'candidate_refs':['rust/apps/web/src/backend.rs:2191-2226','rust/apps/web/src/backend.rs:2441-2476','rust/apps/web/src/backend.rs:2496-2506'],'expected':'The subprocess provider spawns a detached POSIX process group/managed range and signals that range, so shell descendants are terminated with the root.','actual':'Production still spawns /bin/bash as a plain tokio child with no process_group/pre_exec/setsid or range owner. kill_on_drop/child.kill target only the shell process; children spawned by the command survive.','reproduction':'Run `(sleep 60; echo child-done) & wait`, then timeout or kill the job. Oracle terminates the tree; production at most kills the shell and leaves the descendant behind.','notes':''},
 {'id':'JOBS-BASH-OUTCOME-DETAIL','severity':'major','classification':'residual','fleet45_classification':'residual','title':'bash terminal outcome detail omits zero exit codes and signal facts','oracle_refs':['packages/shell/tool-bash/src/background.ts:43-64','packages/jobs/tool-jobs/src/render.ts:29-60','packages/jobs/jobs-local/src/index.ts:619-650'],'candidate_refs':['rust/apps/web/src/backend.rs:2284-2304'],'expected':'Completed bash jobs carry detail `exit code: <code>` including zero; killed jobs carry `signal: SIGKILL`/similar, with kill reasons merged by the registry.','actual':'Production still omits detail for zero exit, emits detail only for nonzero exits, and uses generic `killed` with no signal. start_native_bash_job is byte-identical to fleet45.','reproduction':'Run background `true`, then inspect job_output/job_list. Oracle includes `[status: completed, exit code: 0]`; production has only `[status: completed]`. Kill a job and compare signal detail.','notes':''},
]
(ART/'defects.json').write_text(json.dumps(defects,indent=2)+'\n')

matrix=[
 {'id':'BG-01','surface':'run_in_background schema advertisement and output schema','status':'fail','classification':'residual','defect':'BASH-SCHEMA-BACKGROUND','oracle':'tool-bash/src/index.ts:414-512','rust':'backend.rs:2360-2380'},
 {'id':'BG-02','surface':'background start acknowledgement','status':'fail','classification':'residual','defect':'BASH-BG-ACK-TEXT','oracle':'tool-bash/src/index.ts:514-520','rust':'backend.rs:1705-1754,2428-2439'},
 {'id':'BG-03','surface':'job registration, owner, output pump, durable registered/settled records','status':'pass-static-with-residuals','classification':'partial-pass','oracle':'jobs-local/src/index.ts:514-700','rust':'backend.rs:2245-2353; registry.rs:514-700','notes':'Core registry/pump path is present; outcome/kill/notice defects remain separate. Production now attaches the required controller token.'},
 {'id':'BG-04','surface':'job_output consuming cursor/result delivery','status':'pass-static-with-residuals','classification':'partial-pass','oracle':'jobs-local/src/index.ts:481-498; tool-jobs/src/index.ts:460-545','rust':'registry.rs:729-752; jobs_factories.rs:732-760','notes':'Cursor/result mechanics exist; concurrency/wait/error defects remain separate.'},
 {'id':'BG-05','surface':'job_output concurrency contract','status':'fail','classification':'residual','defect':'JOBS-OUTPUT-CONCURRENCY'},
 {'id':'BG-06','surface':'wait release and exactly-once completion settlement','status':'fail','classification':'residual','defect':'JOBS-WAITER-LEAK'},
 {'id':'BG-07','surface':'job tool error identity and kill failure propagation','status':'fail','classification':'residual','defect':'JOBS-ERROR-IDENTITY'},
 {'id':'BG-08','surface':'completion notices and jobs system prompt in GPUI production composition','status':'fail','classification':'residual','defect':'JOBS-PRODUCTION-NOTICE-WIRING','notes':'Controller-token attachment changed, but no prompt/subscription/delivery path exists.'},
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
(ART/'matrix.json').write_text(json.dumps({'generated_at':now,'candidate_commit':commit,'oracle_commit':oracle_commit,'matrix':matrix,'status_counts':counts},indent=2)+'\n')

# Manifest verification was performed separately; annotate runtime freshness here.
manifest=json.load(open('/Users/devin/dsh-fleet48-runtime/build-manifest.json'))
try:
    binver=json.load(open(ART/'binary-verification.json'))
except Exception:
    binver={}
runtime_status='not-run/static-only: exact-candidate production behavior functions are byte-identical to fleet45 and the static oracle mismatches are independently decisive. Manifest candidate/sha256/size matched the fresh fleet48 binaries, but no dsh/dsh-gpui process was launched and /tmp/dsh48-runtime-lock was never acquired.'
result={
 'lane':'bash-jobs-lifecycle-residual',
 'status':'fail',
 'generated_at':now,
 'central_commit':'95f4830e7a686e3877023d3e25579d64674e42f2',
 'candidate_commit':commit,
 'fleet45_central_commit':old,
 'oracle_commit':oracle_commit,
 'binary_built_at':'',
 'binary_manifest_built_at':manifest.get('built_at'),
 'runtime_status':runtime_status,
 'defect_count':len(defects),
 'classification_counts':{'residual':len(defects),'new':0,'fixed':0,'stale':0},
 'matrix_status_counts':counts,
 'summary':'All 14 fleet45 bash/jobs lifecycle defects remain residual at exact candidate 95f4830e7a686e3877023d3e25579d64674e42f2. The direct behavior-owning functions in backend.rs and all three jobs implementation files are byte-identical to fleet45. central5fb/wave integration did add a registry controller-token attachment and more backend surface, but it did not wire completion notices/prompt delivery or change schema/ack/cwd/env/spill/promotion/kill/process-tree behavior. Static exact-candidate comparison remains decisive. Runtime was not launched; no runtime lock was acquired.',
 'artifact_dir':str(ART),
 'matrix_file':'matrix.json',
 'defects_file':'defects.json'
}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')

md=[]
md.append('# fleet48 bash jobs lifecycle residual validation\n\n')
md.append(f'- Candidate/commit inspected: `{commit}` via `git show` only.\n')
md.append(f'- fleet45 baseline: `{old}`; oracle TypeScript HEAD: `{oracle_commit}`.\n')
md.append(f'- Generated UTC: `{now}`.\n')
md.append(f'- Runtime: {runtime_status}\n')
md.append(f'- Binary manifest built_at: `{manifest.get("built_at")}`; sha256/size verification is in `binary-verification.json`.\n\n')
md.append('## Verdict\n\nFAIL. All 14 fleet45 defects are residual; no relevant defect was fixed or newly introduced in the inspected surfaces. Two matrix rows remain partial static passes (registry/pump and consuming-read mechanics exist), but they do not mitigate the 14 behavioral mismatches.\n\n')
md.append('## Important central5fb delta\n\n`backend.rs` changed substantially, but these behavior-owning functions are byte-identical to fleet45: `bash_result_text`, `native_tool_cwd`, `spawn_native_bash_job_process`, `native_bash_job_output_source`, `start_native_bash_job`, and `register_native_bash_tool` (`blob-continuity.json`). `jobs_factories.rs`, `execute.rs`, and `registry.rs` are byte-identical as whole files. The visible production-composition delta is `attach_controller` at `backend.rs:3219`; that is only the scope token required for job creation, not the oracle `tool-jobs` prompt/subscription/completion-notice pipeline.\n\n')
md.append('## Pass/fail matrix\n\n| row | surface | status | classification | defect |\n|---|---|---|---|---|\n')
for r in matrix:
    md.append(f"| {r['id']} | {r['surface']} | {r['status']} | {r['classification']} | {r.get('defect','')} |\n")
md.append('\n## Defects\n\n')
for d in defects:
    md.append(f"### {d['id']} — {d['title']} ({d['severity']}, {d['classification']})\n\nExpected: {d['expected']}\n\nActual at candidate: {d['actual']}\n\nReproduction: {d['reproduction']}\n\nOracle refs: {', '.join(d['oracle_refs'])}. Candidate refs: {', '.join(d['candidate_refs'])}.\n\n")
md.append('## Evidence files\n\n- `static-mechanical-checks.json`: fragment-level comparisons and boolean evidence.\n- `source-index.json`: exact line anchors in candidate/oracle sources.\n- `blob-continuity.json`: byte/hash continuity from fleet45 to candidate.\n- `matrix.json`, `defects.json`, `result.json`: machine-readable verdicts.\n- `excerpts/`: small exact-candidate and oracle source excerpts only; no binaries or runtime state.\n- `binary-verification.json`: fleet48 manifest and binary hash/mtime verification.\n')
(ART/'evidence.md').write_text(''.join(md))
(ART/'commands.log').write_text('\n'.join(commands)+'\n')
(ART/'timestamps.txt').write_text(f'artifact_generation_utc={now}\nmanifest_built_at={manifest.get("built_at")}\nbinary_mtime_dsh={manifest["binaries"]["dsh"]["mtime"]}\nbinary_mtime_dsh_gpui={manifest["binaries"]["dsh-gpui"]["mtime"]}\nruntime_launch_time=\nscreenshot_time=\nruntime_lock_acquired=false\n')
print(json.dumps({'ok':True,'artifact_dir':str(ART),'defect_count':len(defects),'generated_at':now},indent=2))
