import json, subprocess, hashlib, os, datetime, pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/bash-jobs-lifecycle-residual')
EX=ART/'excerpts'; EX.mkdir(parents=True, exist_ok=True)
repo='/Users/devin/repos/deepseek-harness-gpui'
oracle='/Users/devin/repos/deepseek-harness'
old='94dca89161d346718661593dcac0d0b06be36273'
commit='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
oracle_commit=subprocess.check_output(['git','-C',oracle,'rev-parse','HEAD'],text=True).strip()
now=datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z')
commands=[]

def run(cmd, check=True):
    commands.append(cmd)
    return subprocess.run(cmd,shell=True,text=True,capture_output=True,check=check)
def gitshow(c,path):
    commands.append(f"git -C {repo} show {c}:{path}")
    return subprocess.check_output(['git','-C',repo,'show',f'{c}:{path}'],text=True)
def oracle_show(path):
    commands.append(f"git -C {oracle} show {oracle_commit}:{path}")
    return subprocess.check_output(['git','-C',oracle,'show',f'{oracle_commit}:{path}'],text=True)
def numbered(text,a,b):
    lines=text.splitlines()
    return ''.join(f'{i:5}: {lines[i-1]}\n' for i in range(a,min(b,len(lines))+1))
def write_excerpt(name, pieces):
    (EX/name).write_text(''.join(pieces))

backend=gitshow(commit,'rust/apps/web/src/backend.rs')
jobsfac=gitshow(commit,'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs')
jobexec=gitshow(commit,'rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs')
registry=gitshow(commit,'rust/crates/jobs/jobs-local/src/units/u039c/registry.rs')
desktop=gitshow(commit,'rust/apps/dsh/src/desktop.rs')
desktop_remote=gitshow(commit,'rust/apps/dsh/src/desktop_remote.rs')

write_excerpt('rust-production-bash-direct.txt',[
 'Exact candidate '+commit+' rust/apps/web/src/backend.rs\n',
 '\n--- bash_result_text / temp files / cwd ---\n',numbered(backend,1697,1808),
 '\n--- native background process/job implementation ---\n',numbered(backend,2171,2325),
 '\n--- native bash schema/execute ---\n',numbered(backend,2351,2538),
 '\n--- production direct composition ---\n',numbered(backend,3205,3220),numbered(backend,3314,3323),
])
write_excerpt('rust-production-composition.txt',[
 'Exact candidate production composition\n',
 '\n--- rust/apps/dsh/src/desktop.rs ---\n',numbered(desktop,160,205),
 '\n--- rust/apps/dsh/src/desktop_remote.rs ---\n',numbered(desktop_remote,680,735),
 '\n--- rust/apps/web/src/backend.rs BrowserJobsRegistryFacade (API/UI event forwarding only) ---\n',numbered(backend,2926,3032),
 '\n--- rust/apps/web/src/backend.rs direct jobs/tool composition ---\n',numbered(backend,3205,3220),
])
write_excerpt('rust-jobs.txt',[
 'Exact candidate rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs\n',
 '\n--- facade error/kill mapping ---\n',numbered(jobsfac,341,407),
 '\n--- direct helper: tools only ---\n',numbered(jobsfac,467,503),
 '\n--- full plugin wiring for comparison ---\n',numbered(jobsfac,511,630),
 '\n--- job_output tool ---\n',numbered(jobsfac,679,760),
 '\n--- job_list/job_kill and settlement delivery ---\n',numbered(jobsfac,761,919),
])
write_excerpt('rust-job-wait.txt',[
 'Exact candidate rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs\n',numbered(jobexec,184,251),
])
write_excerpt('rust-job-registry.txt',[
 'Exact candidate rust/crates/jobs/jobs-local/src/units/u039c/registry.rs\n',
 '\n--- start/register/output pump ---\n',numbered(registry,514,700),
 '\n--- read/kill/wait ---\n',numbered(registry,729,866),
 '\n--- settlement/awaited ---\n',numbered(registry,1135,1175),
])

obash=oracle_show('packages/shell/tool-bash/src/index.ts')
orender=oracle_show('packages/shell/tool-bash/src/render.ts')
obashlocal=oracle_show('packages/shell/bash-local/src/index.ts')
oshellenv=oracle_show('packages/shell/shell-env/src/index.ts')
ojobs=oracle_show('packages/jobs/tool-jobs/src/index.ts')
ojreg=oracle_show('packages/jobs/jobs-local/src/index.ts')
oproc_t=oracle_show('packages/subprocess/subprocess/src/types.ts')
oproc=oracle_show('packages/subprocess/subprocess-local/src/spawn.ts')
write_excerpt('oracle-bash.txt',[
 'TypeScript oracle commit '+oracle_commit+'\n',
 '\n--- tool-bash schema/execute ---\n',numbered(obash,414,570),
 '\n--- render.ts ---\n',numbered(orender,11,118),
 '\n--- bash-local resolve/spawn spec ---\n',numbered(obashlocal,90,172),
 '\n--- shell-env collect ---\n',numbered(oshellenv,101,200),
])
write_excerpt('oracle-jobs.txt',[
 'TypeScript oracle commit '+oracle_commit+'\n',
 '\n--- tool-jobs plugin notices/prompt/tools ---\n',numbered(ojobs,313,630),
])
write_excerpt('oracle-job-registry.txt',[
 'TypeScript oracle commit '+oracle_commit+'\n',
 '\n--- access errors/kill/wait/settle ---\n',numbered(ojreg,412,544),numbered(ojreg,619,650),
])
write_excerpt('oracle-process.txt',[
 'TypeScript oracle commit '+oracle_commit+'\n',
 '\n--- subprocess spec ---\n',numbered(oproc_t,77,106),
 '\n--- subprocess tree/escalation/spawn ---\n',numbered(oproc,115,170),numbered(oproc,340,390),numbered(oproc,456,500),
])

# Byte continuity at both whole-file and behavior-owning-section granularity.
def bytes_at(c,f):
    return subprocess.check_output(['git','-C',repo,'show',f'{c}:{f}'])
files=['rust/apps/web/src/backend.rs','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs','rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs','rust/apps/dsh/src/desktop_remote.rs','rust/apps/dsh/src/desktop.rs']
cont={'fleet45_candidate_commit':old,'candidate_commit':commit,'generated_at':now,'files':[],'behavior_sections':[]}
for f in files:
    a=bytes_at(old,f); b=bytes_at(commit,f)
    cont['files'].append({'path':f,'fleet45_sha256':hashlib.sha256(a).hexdigest(),'candidate_sha256':hashlib.sha256(b).hexdigest(),'identical':a==b,'fleet45_bytes':len(a),'candidate_bytes':len(b)})

def extract(text,start_marker,end_marker=None):
    a=text.index(start_marker)
    if end_marker is not None:
        b=text.index(end_marker,a)
        return text[a:b]
    pos=text.index('{',a); depth=0
    for i in range(pos,len(text)):
        if text[i]=='{': depth+=1
        elif text[i]=='}':
            depth-=1
            if depth==0: return text[a:i+1]
    raise ValueError('unbalanced')
backend_old=bytes_at(old,'rust/apps/web/src/backend.rs').decode()
sections=[
 ('bash_result_text','fn bash_result_text','struct BashTempFiles'),
 ('bash_temp_files','struct BashTempFiles','type NativeObservations'),
 ('native_tool_cwd','fn native_tool_cwd','fn native_fs_error'),
 ('native_job_shared_spawn','struct NativeBashJobShared','fn start_native_bash_job'),
 ('native_start_job','fn start_native_bash_job','fn register_native_bash_tool'),
 ('register_native_bash_tool','fn register_native_bash_tool',None),
 ('jobs_composition','let jobs_service = Arc::new','let file_registrations = register_native_file_tools'),
 ('browser_jobs_registry_facade','struct BrowserJobsRegistryFacadeInner','impl api_jobs::JobRegistryFacade for BrowserJobsRegistryFacade'),
]
for name,start,end in sections:
    x=extract(backend_old,start,end); y=extract(backend,start,end)
    cont['behavior_sections'].append({'section':name,'identical':x==y,'fleet45_sha256':hashlib.sha256(x.encode()).hexdigest(),'candidate_sha256':hashlib.sha256(y.encode()).hexdigest(),'bytes':len(y)})
(ART/'blob-continuity.json').write_text(json.dumps(cont,indent=2)+'\n')

checks=[
 {'id':'schema-background-oracle-collect-text','status':'fail','oracle_expect':'Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.','rust_actual':'Run this command as a background job and return its job id.','rust_ref':'rust/apps/web/src/backend.rs:2364','oracle_ref':'packages/shell/tool-bash/src/index.ts:433-435'},
 {'id':'schema-output-oneof-promoted-spill','status':'fail','oracle_expect':'closed oneOf background/promoted/foreground output schemas with spillPath','rust_actual':'output_schema {"type":"object","additionalProperties":true}','rust_ref':'rust/apps/web/src/backend.rs:2366','oracle_ref':'packages/shell/tool-bash/src/index.ts:449-512'},
 {'id':'background-ack-oracle-text','status':'fail','oracle_expect':'`started background job ${value.jobId}`','rust_actual':'generic bash_result_text; no kind-specific background branch, so `(no output)` and `[exit code: 0]` are emitted for a background acknowledgement','rust_ref':'rust/apps/web/src/backend.rs:1701-1750,2367-2372,2424-2435','oracle_ref':'packages/shell/tool-bash/src/index.ts:514-520'},
 {'id':'foreground-timeout-promotion','status':'fail','oracle_expect':'foreground startJob + waitOnJob when jobs and promote are present','rust_actual':'only explicit run_in_background starts a job; timeout child.kill then kind foreground','rust_ref':'rust/apps/web/src/backend.rs:2424-2435,2478-2514','oracle_ref':'packages/shell/tool-bash/src/index.ts:553-567'},
 {'id':'job-output-concurrency','status':'fail','oracle_expect':'job_output omits isConcurrencySafe; only job_list explicitly true','rust_actual':'job_output is_concurrency_safe true','rust_ref':'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:679-701','oracle_ref':'packages/jobs/tool-jobs/src/index.ts:434-555'},
 {'id':'wait-user-steer-cleanup','status':'fail','oracle_expect':'AbortSignal.any releases jobs.wait through registry cleanup','rust_actual':'run_job_output_wait breaks polling and drops pinned wait future before registry.rs:861 cleanup executes','rust_ref':'rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224; rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:837-865','oracle_ref':'packages/jobs/tool-jobs/src/index.ts:476-525'},
 {'id':'job-error-identity','status':'fail','oracle_expect':'JobError codes survive; producer cancel failure propagates','rust_actual':'facade maps errors to strings/type_error and kill maps every non-Requested result to AlreadyFinished','rust_ref':'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:356-405,826-854','oracle_ref':'packages/jobs/jobs-local/src/index.ts:412-429,500-510'},
 {'id':'production-notice-wiring','status':'fail','oracle_expect':'prompt section plus JobsController subscription delivers uncollected settlements','rust_actual':'BrowserBackend directly calls register_tool_jobs_tools; helper registers only tools. attach_controller is retained for admission, but no production direct path invokes ToolJobsController.handle_event or deliver_settlement; the backend subscription only forwards API/UI events','rust_ref':'rust/apps/web/src/backend.rs:2926-3032,3205-3218; rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:467-503','oracle_ref':'packages/jobs/tool-jobs/src/index.ts:313-432'},
 {'id':'kill-lockout','status':'fail','oracle_expect':'producer cancel hook signals live process before lifecycle changes','rust_actual':'done future holds child mutex across wait; cancel try_lock usually fails yet returns Ok','rust_ref':'rust/apps/web/src/backend.rs:2274-2278,2315-2322','oracle_ref':'packages/jobs/jobs-local/src/index.ts:500-510'},
 {'id':'process-group-tree','status':'fail','oracle_expect':'detached POSIX process group / managed range signaled','rust_actual':'plain tokio /bin/bash child, no process group/range owner','rust_ref':'rust/apps/web/src/backend.rs:2187-2195,2438-2446','oracle_ref':'packages/subprocess/subprocess-local/src/spawn.ts:126-151,456-500'},
 {'id':'sigterm-then-sigkill','status':'fail','oracle_expect':'graceMs escalation SIGTERM then SIGKILL','rust_actual':'direct child.kill/start_kill only','rust_ref':'rust/apps/web/src/backend.rs:2315-2322,2492-2502','oracle_ref':'packages/subprocess/subprocess-local/src/spawn.ts:360-376'},
 {'id':'bash-outcome-detail','status':'fail','oracle_expect':'completed jobs detail exit code including zero; killed detail signal merged with reason','rust_actual':'zero exit detail omitted; killed detail generic "killed"','rust_ref':'rust/apps/web/src/backend.rs:2280-2300','oracle_ref':'packages/shell/tool-bash/src/background.ts:43-64; packages/jobs/jobs-local/src/index.ts:619-650'},
 {'id':'spill-complete-output','status':'fail','oracle_expect':'bounded memory plus durable spillPath/complete-output notice','rust_actual':'32KiB tail/no spillPath/temp files deleted; job source spill_path None','rust_ref':'rust/apps/web/src/backend.rs:1752-1798,2224-2238,2511-2512,2532-2533','oracle_ref':'packages/shell/bash-local/src/index.ts:100-106,154-168'},
 {'id':'cwd-projection','status':'fail','oracle_expect':'ctx.workingDirectory.ensure(agent, signal)','rust_actual':'native_tool_cwd reads immutable header cwd/fallback','rust_ref':'rust/apps/web/src/backend.rs:1802-1808,2411-2416','oracle_ref':'packages/shell/tool-bash/src/index.ts:534-535'},
 {'id':'env-builtins','status':'fail','oracle_expect':'ctx.shellEnv.collect(exec) complete DSH_* registry snapshot','rust_actual':'manual hard-coded subset and HOME as DSH_HOME','rust_ref':'rust/apps/web/src/backend.rs:2196-2214,2447-2465','oracle_ref':'packages/shell/shell-env/src/index.ts:164-200'},
]
# Mechanical presence/absence facts exact-candidate only.
facts={
 'oracle_background_text_present_in_oracle': 'Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.' in obash,
 'oracle_ack_text_present_in_oracle': 'started background job ${value.jobId}' in obash,
 'rust_oracle_background_text_present': 'Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.' in backend,
 'rust_ack_text_present': 'started background job' in backend,
 'rust_process_group_or_pre_exec_present': any(x in backend for x in ['process_group(', 'pre_exec', 'setsid']),
 'rust_sigterm_present_in_direct_bash_region': 'SIGTERM' in backend[backend.index('fn register_native_bash_tool'):backend.index('fn register_native_bash_tool')+12000],
 'rust_deliver_settlement_present_in_backend': 'deliver_settlement' in backend,
 'rust_handle_event_present_in_backend': '.handle_event(' in backend,
}
(ART/'static-mechanical-checks.json').write_text(json.dumps({'generated_at':now,'candidate_commit':commit,'oracle_commit':oracle_commit,'facts':facts,'checks':checks},indent=2)+'\n')

notice = run(f"git -C {repo} grep -n -E 'deliver_settlement|attach_controller|SystemPrompt|handle_event|subscribe\\(' {commit} -- rust/apps/web/src/backend.rs rust/apps/dsh/src/desktop.rs rust/apps/dsh/src/desktop_remote.rs | sed -n '1,180p'",check=False)
notice_text='$ '+notice.args+'\nexit '+str(notice.returncode)+'\n'+notice.stdout+notice.stderr
notice_text += '\nInterpretation: backend.rs:2946-2972 is API/UI event forwarding only. attach_controller at backend.rs:3211 only registers controller availability/admission; no direct production path invokes ToolJobsController.handle_event or deliver_settlement, and register_tool_jobs_tools registers only the three tools.\n'
(EX/'production-notice-wiring-grep.txt').write_text(notice_text)
proc = run(f"git -C {repo} grep -n -E 'process_group|pre_exec|CommandExt|setsid|start_kill|kill\\(\\)\\.await|SIGTERM' {commit} -- rust/apps/web/src/backend.rs | sed -n '1,120p'",check=False)
proc_text='$ '+proc.args+'\nexit '+str(proc.returncode)+'\n'+proc.stdout+proc.stderr
proc_text += '\nInterpretation: no process_group/pre_exec/CommandExt/setsid/SIGTERM use exists in the direct bash implementation; only immediate tokio kill/start_kill appears.\n'
(EX/'production-process-grep.txt').write_text(proc_text)

(ART/'commands.log').write_text('\n'.join('# exact command or logical extraction performed\n'+c for c in commands)+'\n')
(ART/'timestamps.txt').write_text(f'artifact_generation_utc={now}\nmanifest_built_at=2026-11-29T06:54:46.166035+00:00\nbinary_mtime_dsh=2026-11-29T06:54:45.939715+00:00\nbinary_mtime_dsh_gpui=2026-11-29T06:54:46.046031+00:00\nruntime_launch_time=\nscreenshot_time=\n')
print(json.dumps({'generated_at':now,'facts':facts,'sections_identical':all(x['identical'] for x in cont['behavior_sections'])},indent=2))
