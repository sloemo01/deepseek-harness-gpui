#!/usr/bin/env python3
"""Exact-candidate static oracle comparison for fleet52 bash-jobs-lifecycle-residual."""
import json, pathlib, subprocess, hashlib
from datetime import datetime, timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/bash-jobs-lifecycle-residual')
RR=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui'); TS=pathlib.Path('/Users/devin/repos/deepseek-harness')
C='c9ff5b7565c004d124b2c523119c712b01256938'; OLD='94dca89161d346718661593dcac0d0b06be36273'
def show(commit,path): return subprocess.run(['git','-C',str(RR),'show',f'{commit}:{path}'],text=True,capture_output=True,check=True).stdout
def blob(commit,path):
 r=subprocess.run(['git','-C',str(RR),'rev-parse',f'{commit}:{path}'],text=True,capture_output=True)
 return r.stdout.strip() if r.returncode==0 else None
def lines(text,a,b):
 ls=text.splitlines(); return '\n'.join(f'{i}: {ls[i-1]}' for i in range(a,min(b,len(ls))+1))+'\n'
def write(name,text): (ART/'excerpts'/name).write_text(text)
files={
 'backend':show(C,'rust/apps/web/src/backend.rs'),
 'desktop_remote':show(C,'rust/apps/dsh/src/desktop_remote.rs'),
 'sandbox':show(C,'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs'),
 'jobsfact':show(C,'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs'),
 'registry':show(C,'rust/crates/jobs/jobs-local/src/units/u039c/registry.rs'),
 'execute':show(C,'rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs'),
 'local':show(C,'rust/crates/subprocess/subprocess-local/src/local.rs'),
 'bashsandbox':show(C,'rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs'),
}
oracle={
 'toolbash':(TS/'packages/shell/tool-bash/src/index.ts').read_text(),
 'render':(TS/'packages/shell/tool-bash/src/render.ts').read_text(),
 'background':(TS/'packages/shell/tool-bash/src/background.ts').read_text(),
 'tooljobs':(TS/'packages/jobs/tool-jobs/src/index.ts').read_text(),
 'jobslocal':(TS/'packages/jobs/jobs-local/src/index.ts').read_text(),
 'spawn':(TS/'packages/subprocess/subprocess-local/src/spawn.ts').read_text(),
}
write('rust-production-backend-native-bash-1915-2137.txt',lines(files['backend'],1915,2137))
write('rust-production-backend-composition-2488-2628.txt',lines(files['backend'],2488,2628))
write('rust-desktop-remote-backend-composition-748-824.txt',lines(files['desktop_remote'],748,824))
write('rust-dormant-shell-schema-render-769-1165.txt',lines(files['sandbox'],769,1165))
write('rust-dormant-bash-jobs-1410-1838.txt',lines(files['sandbox'],1410,1838))
write('rust-dormant-shell-execution-1888-2110.txt',lines(files['sandbox'],1888,2110))
write('rust-jobs-factories-337-405.txt',lines(files['jobsfact'],337,405))
write('rust-jobs-factories-467-585.txt',lines(files['jobsfact'],467,585))
write('rust-jobs-factories-635-875.txt',lines(files['jobsfact'],635,875))
write('rust-registry-wait-settle-770-875-and-1140-1185.txt',lines(files['registry'],770,875)+'\n'+lines(files['registry'],1140,1185))
write('rust-tool-jobs-execute-wait-184-245.txt',lines(files['execute'],184,245))
write('rust-subprocess-local-process-17-190.txt',lines(files['local'],17,190))
write('oracle-tool-bash-schema-lifecycle-300-590.txt',lines(oracle['toolbash'],300,590))
write('oracle-tool-bash-render-1-118.txt',lines(oracle['render'],1,118))
write('oracle-tool-bash-background-43-144.txt',lines(oracle['background'],43,144))
write('oracle-tool-jobs-250-432.txt',lines(oracle['tooljobs'],250,432))
write('oracle-tool-jobs-434-614.txt',lines(oracle['tooljobs'],434,614))
write('oracle-jobs-local-412-650.txt',lines(oracle['jobslocal'],412,650))
write('oracle-subprocess-spawn-126-151-and-340-500.txt',lines(oracle['spawn'],126,151)+'\n'+lines(oracle['spawn'],340,500))
# Mechanical facts. These are exact-string/source checks, not similarity assertions.
be=files['backend']; sf=files['sandbox']; jf=files['jobsfact']; rg=files['registry']; ex=files['execute']; loc=files['local']
facts={
 'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'candidate_commit':C,'oracle_commit':'4b399c39a6d1479cd84ca591b4d7c88e24d38a96',
 'production_composition':{
  'desktop_remote_uses_default_backend_options':'..dsh_app_web::backend::BrowserBackendOptions::default()' in files['desktop_remote'],
  'backend_default_legacy_tools_none':'legacy_tools: None' in be,
  'backend_registers_native_bash':'let bash_registration = register_native_bash_tool(&tool_registry)?;' in be,
  'native_bash_schema_has_run_in_background':'run_in_background' in be[be.find('fn register_native_bash_tool'):be.find('async fn activate_legacy_tooling')],
  'native_bash_schema_has_workdir':'workdir' in be[be.find('fn register_native_bash_tool'):be.find('async fn activate_legacy_tooling')],
  'native_bash_uses_process_group':'process_group' in be[be.find('fn register_native_bash_tool'):be.find('async fn activate_legacy_tooling')],
  'backend_registers_job_tools':'job_output' in be and 'job_kill' in be and 'job_list' in be,
  'backend_installs_tool_jobs_controller':'.handle_event' in be or 'deliver_settlement' in be,
 },
 'dormant_app_boot':{
  'shell_schema_mentions_background':'"run_in_background"' in sf,
  'oracle_background_description_exact':'Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.' in sf,
  'oracle_timeout_promotion_description_exact':'on expiry the command moves to the background as a job instead of being killed' in sf,
  'background_ack_exact':'started background job' in sf,
  'background_ack_actual':'[running in background job {}]' in sf,
  'foreground_output_exitcode_integer':'"exitCode": { "oneOf": [{ "type": "integer" }, { "type": "null" }] }' in sf,
  'foreground_output_exitcode_number':'"exitCode": { "oneOf": [{ "type": "number" }, { "type": "null" }] }' in sf,
  'job_source_spill_none':'spill_path: None' in sf,
  'normalized_bash_stdout_spill_none':'stdout_spill: None' in sf,
  'bash_outcome_includes_zero_exit':'format!("exit code: {}", result.exit_code.unwrap_or(0))' in sf,
  'promotion_path_present':'return wait_on_bash_job' in sf,
  'kill_shared_process_no_child_mutex':'process.kill();' in sf and 'cancel_token.cancel();' in sf,
  'session_cwd_reads_header_not_projection':'agent.header().cwd.clone()' in sf,
  'working_directory_service_absent':'workingDirectory' not in sf,
  'shell_env_profile_none':'profile: None' in sf and 'node_executable: None' in sf,
 },
 'jobs_layer':{
  'plugin_prompt_and_delivery_wiring_present':'tj::SYSTEM_PROMPT_TEXT' in jf and 'deliver_settlement' in jf and 'attach_controller' in jf,
  'job_output_concurrency_true':'is_concurrency_safe: Some(Arc::new(|_| true))' in jf[jf.find('fn job_output_tool'):jf.find('impl Clone for ComposedJobsFacade')],
  'job_list_concurrency_true':'is_concurrency_safe: Some(Arc::new(|_| true))' in jf[jf.find('fn job_list_tool'):jf.find('fn job_kill_tool')],
  'facade_read_error_string_only':'.map_err(|error| error.message)' in jf,
  'facade_kill_maps_nonrequested_already_finished':'_ => ToolKillResult::AlreadyFinished' in jf,
  'registry_removes_waiter_when_future_completes':'job.waiter_ids.remove(&waiter_id);' in rg,
  'tool_drops_wait_future_on_user_steer':'break true;' in ex and 'tokio::pin!(wait);' in ex,
  'tool_wait_has_no_drop_cleanup':'impl Drop' not in ex,
 },
 'process_control':{
  'local_provider_process_group_zero':'command.process_group(0);' in loc,
  'local_provider_group_kill':'kill_process_group(group, Signal::KILL)' in loc,
  'local_provider_sigterm_present':'Signal::TERM' in loc or 'SIGTERM' in loc,
  'production_backend_process_group':'.process_group' in be[be.find('fn register_native_bash_tool'):be.find('async fn activate_legacy_tooling')],
  'production_backend_kill_on_drop':'kill_on_drop(true)' in be,
 },
 'blob_continuity':{}
}
for p in ['rust/apps/web/src/backend.rs','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs','rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs','rust/crates/subprocess/subprocess-local/src/local.rs']:
 facts['blob_continuity'][p]={'fleet45_central028':blob(OLD,p),'centralc9ff':blob(C,p),'changed':blob(OLD,p)!=blob(C,p)}
(ART/'static-mechanical-checks.json').write_text(json.dumps(facts,indent=2,sort_keys=True))
print(json.dumps(facts,indent=2,sort_keys=True))
