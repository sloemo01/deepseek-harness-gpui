#!/usr/bin/env python3
import hashlib, json, os, subprocess
from datetime import datetime, timezone
from pathlib import Path

COMMIT='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
RUST=Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=Path('/Users/devin/repos/deepseek-harness')
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/bash-jobs-lifecycle-residual')
EX=OUT/'excerpts'
EX.mkdir(parents=True, exist_ok=True)

def now():
    return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

def git_show(path):
    return subprocess.check_output(['git','-C',str(RUST),'show',f'{COMMIT}:{path}'], text=True)

def write_numbered(dest, text, ranges):
    lines=text.splitlines()
    chunks=[]
    for start,end in ranges:
        chunks.append(f'--- lines {start}-{end} ---')
        for n in range(start, min(end,len(lines))+1):
            chunks.append(f'{n:5d}\t{lines[n-1]}')
    (EX/dest).write_text('\n'.join(chunks)+'\n')

def oracle_numbered(dest, path, ranges):
    write_numbered(dest, (ORACLE/path).read_text(), ranges)

def candidate_numbered(dest, path, ranges):
    write_numbered(dest, git_show(path), ranges)

# Exact-candidate excerpts (never the mutable parent checkout).
candidate_numbered('candidate-gpui-backend-bash.txt','rust/apps/web/src/backend.rs',[(1770,1805),(1864,2085),(2465,2505)])
candidate_numbered('candidate-desktop-remote.txt','rust/apps/dsh/src/desktop_remote.rs',[(754,772)])
candidate_numbered('candidate-shell-schema.txt','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs',[(769,892),(930,1178)])
candidate_numbered('candidate-shell-jobs.txt','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs',[(1398,1607),(1702,1831),(1969,2095),(2213,2275)])
candidate_numbered('candidate-jobs-factories.txt','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs',[(252,400),(467,587),(635,817),(819,880)])
candidate_numbered('candidate-tool-jobs-execute.txt','rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs',[(184,251)])
candidate_numbered('candidate-jobs-registry.txt','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs',[(770,875),(1120,1187)])
candidate_numbered('candidate-subprocess-local.txt','rust/crates/subprocess/subprocess-local/src/local.rs',[(17,69),(174,189),(260,274)])
candidate_numbered('candidate-agent-inbox-status.txt','rust/crates/core/agent/src/live.rs',[(592,618),(923,986)])
candidate_numbered('candidate-base-composition.txt','rust/crates/bundle/base/oracle/cordis.patch.yml',[(96,98),(284,297)])
# Oracle excerpts at oracle HEAD 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.
oracle_numbered('oracle-tool-bash.txt',Path('packages/shell/tool-bash/src/index.ts'),[(414,567)])
oracle_numbered('oracle-bash-background-render.txt',Path('packages/shell/tool-bash/src/background.ts'),[(43,144)])
oracle_numbered('oracle-bash-render.txt',Path('packages/shell/tool-bash/src/render.ts'),[(11,118)])
oracle_numbered('oracle-tool-jobs.txt',Path('packages/jobs/tool-jobs/src/index.ts'),[(372,614)])
oracle_numbered('oracle-jobs-local.txt',Path('packages/jobs/jobs-local/src/index.ts'),[(412,544),(619,650)])
oracle_numbered('oracle-subprocess-local.txt',Path('packages/subprocess/subprocess-local/src/spawn.ts'),[(126,151),(360,388),(462,500)])

# Mechanical static checks. `present` means the exact byte sequence exists in the exact-candidate source.
backend=git_show('rust/apps/web/src/backend.rs')
sandbox=git_show('rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs')
jobsfac=git_show('rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs')
tjobs=git_show('rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs')
subproc=git_show('rust/crates/subprocess/subprocess-local/src/local.rs')
base=git_show('rust/crates/bundle/base/oracle/cordis.patch.yml')
checks={
 'gpui_backend_registers_only_builtin_bash_before_optional_legacy': 'let bash_registration = register_native_bash_tool(&tool_registry)?;' in backend,
 'gpui_desktop_remote_leaves_legacy_tools_default_none': 'BrowserBackendOptions {' in git_show('rust/apps/dsh/src/desktop_remote.rs') and '..dsh_app_web::backend::BrowserBackendOptions::default()' in git_show('rust/apps/dsh/src/desktop_remote.rs'),
 'gpui_builtin_bash_schema_mentions_run_in_background': 'run_in_background' in backend[backend.index('fn register_native_bash_tool'):backend.index('pub struct LegacyToolingRuntime')],
 'gpui_builtin_bash_output_schema_open_object': 'output_schema: json!({"type":"object","additionalProperties":true})' in backend,
 'native_profile_base_composes_jobs_tool_bash_tool_jobs': all(x in base for x in ["@deepseek-ai/dsh-jobs-local","@deepseek-ai/dsh-tool-bash","@deepseek-ai/dsh-tool-jobs"]),
 'native_schema_has_run_in_background': 'run_in_background' in sandbox,
 'native_schema_oracle_exact_background_description': 'Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.' in sandbox,
 'native_timeout_text_promotes': 'on expiry the command moves to the background as a job instead of being killed' in sandbox,
 'native_background_ack_exact': '`started background job' in sandbox or 'started background job' in sandbox,
 'native_background_ack_actual_running_in_background': '[running in background job' in sandbox,
 'native_foreground_timeout_promotion_implemented': 'return wait_on_bash_job' in sandbox and '"kind":"promoted"' in sandbox,
 'native_cwd_uses_header_not_working_directory_ensure': 'agent.header().cwd.clone()' in sandbox,
 'native_env_profile_facts_missing_at_call_site': 'profile: None' in sandbox and 'node_executable: None' in sandbox,
 'native_job_source_spill_hardcoded_none': 'spill_path: None' in sandbox,
 'native_normalized_bash_foreground_spill_hardcoded_none': 'stdout_spill: None' in sandbox and 'stderr_spill: None' in sandbox,
 'job_output_marked_concurrency_safe': 'fn job_output_tool' in jobsfac and 'is_concurrency_safe: Some(Arc::new(|_| true))' in jobsfac[jobsfac.index('fn job_output_tool'):jobsfac.index('fn job_list_tool')],
 'tool_wait_pinned_future_dropped_on_user_steer': 'tokio::pin!(wait);' in tjobs and 'break true;' in tjobs and 'begin_released_read' in tjobs,
 'jobs_facade_errors_erase_identity': '.map_err(|error| error.message)' in jobsfac,
 'jobs_facade_kill_maps_err_to_already_finished': '_ => ToolKillResult::AlreadyFinished' in jobsfac,
 'production_subprocess_stop_uses_sigkill_only': 'kill_process_group(group, Signal::KILL)' in subproc and 'Signal::TERM' not in subproc,
 'production_subprocess_process_group_present': 'command.process_group(0)' in subproc,
}
(OUT/'static-mechanical-checks.json').write_text(json.dumps({'generated_at':now(),'candidate_commit':COMMIT,'checks':checks},indent=2)+'\n')

manifest_path=Path('/Users/devin/dsh-fleet51-runtime/build-manifest.json')
manifest=json.loads(manifest_path.read_text())
files={}
for name,info in manifest.get('files',{}).items():
    p=Path(manifest['target_dir'])/'release'/name
    row={'path':str(p),'exists':p.exists()}
    if p.exists():
        h=hashlib.sha256()
        with p.open('rb') as f:
            for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
        st=p.stat()
        row.update({
          'sha256':h.hexdigest(),'sha256_matches_manifest':h.hexdigest()==info.get('sha256'),
          'size':st.st_size,'size_matches_manifest':st.st_size==info.get('size'),
          'mtime_utc':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),
          'manifest_mtime':info.get('mtime'),'mtime_matches_manifest':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z')==info.get('mtime','').replace('+00:00','Z')
        })
    files[name]=row
(OUT/'binary-verification.json').write_text(json.dumps({'generated_at':now(),'manifest_path':str(manifest_path),'manifest':manifest,'files':files},indent=2)+'\n')
(OUT/'timestamps.txt').write_text(f'generated_at={now()}\nstatic_only=true\n')
print(json.dumps({'ok':True,'out':str(OUT),'checks_failed':[k for k,v in checks.items() if not v]},indent=2))
