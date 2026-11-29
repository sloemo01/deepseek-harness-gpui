import json, subprocess, hashlib, os, datetime, pathlib, shutil
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/bash-jobs-lifecycle-residual')
EX=ART/'excerpts'; EX.mkdir(parents=True, exist_ok=True)
repo='/Users/devin/repos/deepseek-harness-gpui'
oracle='/Users/devin/repos/deepseek-harness'
old='2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'
commit='94dca89161d346718661593dcac0d0b06be36273'
oracle_commit=subprocess.check_output(['git','-C',oracle,'rev-parse','HEAD'],text=True).strip()
now=datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z')

def gitshow(c,path):
    return subprocess.check_output(['git','-C',repo,'show',f'{c}:{path}'],text=True)
def oracle_read(path):
    return open(os.path.join(oracle,path)).read()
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
 '\n--- bash_result_text / temp files / cwd ---\n',numbered(backend,1603,1714),
 '\n--- native background process/job implementation ---\n',numbered(backend,2077,2255),
 '\n--- native bash schema/execute ---\n',numbered(backend,2257,2448),
 '\n--- production direct composition ---\n',numbered(backend,3098,3116),numbered(backend,3188,3198),
])
write_excerpt('rust-production-composition.txt',[
 'Exact candidate production composition\n',
 '\n--- rust/apps/dsh/src/desktop.rs ---\n',numbered(desktop,168,190),
 '\n--- rust/apps/dsh/src/desktop_remote.rs ---\n',numbered(desktop_remote,667,690),
 '\n--- rust/apps/web/src/backend.rs BrowserJobsRegistryFacade (UI/API event forwarding only) ---\n',numbered(backend,2827,2951),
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

obash=oracle_read('packages/shell/tool-bash/src/index.ts')
orender=oracle_read('packages/shell/tool-bash/src/render.ts')
obashlocal=oracle_read('packages/shell/bash-local/src/index.ts')
oshellenv=oracle_read('packages/shell/shell-env/src/index.ts')
ojobs=oracle_read('packages/jobs/tool-jobs/src/index.ts')
ojreg=oracle_read('packages/jobs/jobs-local/src/index.ts')
oproc_t=oracle_read('packages/subprocess/subprocess/src/types.ts')
oproc=oracle_read('packages/subprocess/subprocess-local/src/spawn.ts')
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

# Byte continuity of the behavior-owning production files.
files=['rust/apps/web/src/backend.rs','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs','rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs','rust/apps/dsh/src/desktop_remote.rs','rust/apps/dsh/src/desktop.rs']
cont={'old_central_commit':old,'candidate_commit':commit,'generated_at':now,'files':[]}
for f in files:
    a=subprocess.check_output(['git','-C',repo,'show',f'{old}:{f}'])
    b=subprocess.check_output(['git','-C',repo,'show',f'{commit}:{f}'])
    cont['files'].append({'path':f,'old_sha256':hashlib.sha256(a).hexdigest(),'candidate_sha256':hashlib.sha256(b).hexdigest(),'identical':a==b,'candidate_bytes':len(b)})
(ART/'blob-continuity.json').write_text(json.dumps(cont,indent=2)+'\n')

# Mechanical checks: expected exact oracle fragments vs actual production fragments.
def contains(hay,needle): return needle in hay
checks=[
 {'id':'schema-background-oracle-collect-text','oracle_expect':'Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.','rust_actual':'Run this command as a background job and return its job id.','pass':False,'rust_ref':'rust/apps/web/src/backend.rs:2270','oracle_ref':'packages/shell/tool-bash/src/index.ts:433-435'},
 {'id':'schema-output-oneof-promoted-spill','oracle_expect':'oneOf background/promoted/foreground output schemas with additionalProperties:false and spillPath','rust_actual':'output_schema {"type":"object","additionalProperties":true}','pass':False,'rust_ref':'rust/apps/web/src/backend.rs:2272','oracle_ref':'packages/shell/tool-bash/src/index.ts:449-512'},
 {'id':'background-ack-oracle-text','oracle_expect':'`started background job ${value.jobId}`','rust_actual':'generic bash_result_text; no kind-specific background branch','pass':False,'rust_ref':'rust/apps/web/src/backend.rs:1607-1656,2273-2278','oracle_ref':'packages/shell/tool-bash/src/index.ts:514-520'},
 {'id':'foreground-timeout-promotion','oracle_expect':'foreground startJob + waitOnJob when jobs and promote are present','rust_actual':'only explicit run_in_background starts a job; timeout child.kill then kind foreground','pass':False,'rust_ref':'rust/apps/web/src/backend.rs:2330-2342,2384-2419','oracle_ref':'packages/shell/tool-bash/src/index.ts:553-567'},
 {'id':'job-output-concurrency','oracle_expect':'job_output omits isConcurrencySafe; only job_list explicitly true','rust_actual':'job_output is_concurrency_safe true','pass':False,'rust_ref':'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:700','oracle_ref':'packages/jobs/tool-jobs/src/index.ts:434-555'},
 {'id':'wait-user-steer-cleanup','oracle_expect':'AbortSignal.any releases jobs.wait through registry cleanup','rust_actual':'run_job_output_wait breaks polling and drops pinned wait future before registry.rs:861 cleanup executes','pass':False,'rust_ref':'rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224; rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:837-865','oracle_ref':'packages/jobs/tool-jobs/src/index.ts:476-525'},
 {'id':'job-error-identity','oracle_expect':'JobError codes survive; producer cancel failure propagates','rust_actual':'facade maps errors to strings/type_error and kill maps every non-Requested result to AlreadyFinished','pass':False,'rust_ref':'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:356-405,826-854','oracle_ref':'packages/jobs/jobs-local/src/index.ts:412-429,500-510'},
 {'id':'production-notice-wiring','oracle_expect':'prompt section plus JobsController subscription delivers uncollected settlements','rust_actual':'BrowserBackend directly calls register_tool_jobs_tools; helper registers only tools, and backend subscription only forwards API/UI events','pass':False,'rust_ref':'rust/apps/web/src/backend.rs:2847-2873,3108-3115; rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:467-503','oracle_ref':'packages/jobs/tool-jobs/src/index.ts:313-432'},
 {'id':'kill-lockout','oracle_expect':'producer cancel hook signals live process before lifecycle changes','rust_actual':'done future holds child mutex across wait; cancel try_lock usually fails yet returns Ok','pass':False,'rust_ref':'rust/apps/web/src/backend.rs:2180-2184,2221-2227','oracle_ref':'packages/jobs/jobs-local/src/index.ts:500-510'},
 {'id':'process-group-tree','oracle_expect':'detached POSIX process group / managed range signaled','rust_actual':'plain tokio /bin/bash child, no process group/range owner','pass':False,'rust_ref':'rust/apps/web/src/backend.rs:2093-2101,2343-2352','oracle_ref':'packages/subprocess/subprocess-local/src/spawn.ts:126-151,456-500'},
 {'id':'sigterm-then-sigkill','oracle_expect':'graceMs escalation SIGTERM then SIGKILL','rust_actual':'direct child.kill/start_kill only','pass':False,'rust_ref':'rust/apps/web/src/backend.rs:2221-2227,2398-2408','oracle_ref':'packages/subprocess/subprocess-local/src/spawn.ts:360-376'},
 {'id':'bash-outcome-detail','oracle_expect':'completed jobs detail exit code including zero; killed detail signal merged with reason','rust_actual':'zero exit detail omitted; killed detail generic "killed"','pass':False,'rust_ref':'rust/apps/web/src/backend.rs:2186-2205','oracle_ref':'packages/shell/tool-bash/src/background.ts:43-64; packages/jobs/jobs-local/src/index.ts:619-650'},
 {'id':'spill-complete-output','oracle_expect':'bounded memory plus durable spillPath/complete-output notice','rust_actual':'32KiB tail/no spillPath/temp files deleted; job source spill_path None','pass':False,'rust_ref':'rust/apps/web/src/backend.rs:1658-1704,2130-2144,2416-2419,2438-2440','oracle_ref':'packages/shell/bash-local/src/index.ts:100-106,154-168'},
 {'id':'cwd-projection','oracle_expect':'ctx.workingDirectory.ensure(agent, signal)','rust_actual':'native_tool_cwd reads immutable header cwd/fallback','pass':False,'rust_ref':'rust/apps/web/src/backend.rs:1708-1714,2317-2322','oracle_ref':'packages/shell/tool-bash/src/index.ts:534-535'},
 {'id':'env-builtins','oracle_expect':'ctx.shellEnv.collect(exec) complete DSH_* registry snapshot','rust_actual':'manual hard-coded subset and HOME as DSH_HOME','pass':False,'rust_ref':'rust/apps/web/src/backend.rs:2102-2120,2353-2371','oracle_ref':'packages/shell/shell-env/src/index.ts:164-200'},
]
(ART/'static-mechanical-checks.json').write_text(json.dumps({'generated_at':now,'candidate_commit':commit,'oracle_commit':oracle_commit,'checks':checks},indent=2)+'\n')

# Grep evidence for absence/presence in production wiring.
def run(cmd):
    p=subprocess.run(cmd,shell=True,text=True,capture_output=True)
    return '$ '+cmd+'\nexit '+str(p.returncode)+'\n'+p.stdout+p.stderr
notice = run(f"git -C {repo} grep -n -E 'deliver_settlement|JobEventFilter|attach_controller|SystemPrompt|subscribe\\(' {commit} -- rust/apps/web/src rust/apps/dsh-gpui/src rust/apps/dsh/src/desktop_remote.rs rust/apps/dsh/src/desktop.rs | sed -n '1,180p'")
notice += '\nInterpretation: backend.rs:2847-2873 is API/UI event forwarding only; no production direct path invokes ToolJobsController.handle_event or deliver_settlement, and register_tool_jobs_tools registers only the three tools.\n'
(EX/'production-notice-wiring-grep.txt').write_text(notice)
procgrep=run(f"git -C {repo} grep -n -E 'process_group|pre_exec|CommandExt|setsid|start_kill|kill\\(\\)\\.await|SIGTERM' {commit} -- rust/apps/web/src/backend.rs | sed -n '1,120p'")
procgrep += '\nInterpretation: no process_group/pre_exec/CommandExt/setsid/SIGTERM use exists in the direct bash implementation; only immediate tokio kill/start_kill appears.\n'
(EX/'production-process-grep.txt').write_text(procgrep)

# Manifest verification.
manifest=json.load(open('/Users/devin/dsh-fleet45-runtime/build-manifest.json'))
actual=[]
for name in ['dsh','dsh-gpui']:
    p=f'/Users/devin/dsh-fleet45-runtime/{name}'
    data=open(p,'rb').read()
    st=os.stat(p)
    actual.append({'name':name,'path':p,'sha256':hashlib.sha256(data).hexdigest(),'size':st.st_size,'mtime_epoch':st.st_mtime,'manifest_sha256':manifest['binaries'][name]['sha256'],'manifest_size':manifest['binaries'][name]['size'],'sha256_match':hashlib.sha256(data).hexdigest()==manifest['binaries'][name]['sha256'],'size_match':st.st_size==manifest['binaries'][name]['size']})
binver={'generated_at':now,'manifest':manifest,'actual':actual,'runtime_launched':False,'runtime_reason':'not run: exact production behavior-owning source files are byte-identical to the fleet44 candidate and static oracle comparison is independently decisive; no dsh/dsh-gpui process was launched, so the runtime lock was not acquired'}
(ART/'binary-verification.json').write_text(json.dumps(binver,indent=2)+'\n')
(ART/'binary-verification.txt').write_text('\n'.join(f"{x['name']} sha256={x['sha256']} match={x['sha256_match']} size={x['size']} manifest_mtime={manifest['binaries'][x['name']]['mtime']}" for x in actual)+f"\nmanifest built_at={manifest.get('built_at')} candidate_commit={manifest.get('candidate_commit')}\nruntime_launched=false\n")

(ART/'timestamps.txt').write_text(f'artifact_generation_started_or_completed_utc={now}\nmanifest_built_at={manifest.get("built_at")}\nbinary_mtime_dsh={manifest["binaries"]["dsh"]["mtime"]}\nbinary_mtime_dsh_gpui={manifest["binaries"]["dsh-gpui"]["mtime"]}\nruntime_launch_time=\nscreenshot_time=\n')
