#!/usr/bin/env python3
import hashlib,json,subprocess
from pathlib import Path
COMMIT='725e33f29b3c3e336fa9aade145c7de68d95701b'
OLD='4265dcaee0524760e053106a80a1dab890e3831f'
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/bash-jobs-lifecycle-residual')
files=[
'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs',
'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs',
'rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs',
'rust/crates/jobs/tool-jobs/src/units/u037b/schema.rs',
'rust/crates/jobs/tool-jobs/src/units/u037b/render.rs',
'rust/crates/jobs/tool-jobs/src/units/u037b/controller.rs',
'rust/crates/jobs/jobs-local/src/units/u039c/registry.rs',
'rust/crates/subprocess/subprocess-local/src/local.rs',
'rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs',
'rust/crates/api/session-controller/src/units/u002/composer.rs',
'rust/crates/bundle/headless/src/units/u103a/runner.rs',
'rust/apps/dsh/src/desktop.rs',
'rust/apps/dsh/src/desktop_remote.rs',
'rust/apps/web/src/backend.rs',
]
def gitshow(commit,path):
 return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}']).decode()
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
src={p:gitshow(COMMIT,p) for p in files}
old={}
unchanged=[]; changed=[]; missing=[]
for p in files:
 try: old[p]=gitshow(OLD,p)
 except subprocess.CalledProcessError: missing.append(p); continue
 (unchanged if old[p]==src[p] else changed).append(p)

def has(path,needle): return needle in src[path]
def lacks(path,needle): return needle not in src[path]
sandbox=files[0]; jobsf=files[1]; execute=files[2]; registry=files[6]; local=files[7]; bashmod=files[8]
checks={
 'BASH-SCHEMA-RESIDUAL-MISMATCH':{
  'oracle_promoted_timeout_copy_present':has(sandbox,'on expiry the command moves to the background as a job instead of being killed'),
  'oracle_background_copy_present':has(sandbox,'Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.'),
  'conditional_background_projection_present':has(sandbox,'properties.remove("run_in_background")'),
  'exitcode_number_not_integer':has(sandbox,'"exitCode": { "oneOf": [{ "type": "number" }, { "type": "null" }] }'),
  'closed_validation_object_still_used':has(sandbox,'let parameter_validation = Value::Object(parameters.clone());') and has(sandbox,'schema_violation_error(&parameter_validation, &args)?') and has(sandbox,'"additionalProperties": false'),
 },
 'BASH-BG-ACK-TEXT':{
  'candidate_nonoracle_ack':has(sandbox,'"[running in background job {}]"'),
  'oracle_ack_absent':lacks(sandbox,'started background job'),
 },
 'BASH-CWD-PROJECTION':{
  'uses_header_cwd':has(sandbox,'agent.header().cwd.clone()'),
  'workspace_fallback':has(sandbox,'unwrap_or_else(|| policy.workspace_root.clone())'),
  'no_working_directory_ensure':lacks(sandbox,'workingDirectory.ensure') and lacks(sandbox,'working_directory.ensure'),
 },
 'BASH-ENV-BUILTINS':{
  'profile_none':has(sandbox,'profile: None'),
  'node_executable_none':has(sandbox,'node_executable: None'),
 },
 'BASH-SPILL-LOSS':{
  'collected_output_no_spill_field':has(bashmod,'pub struct CollectedOutput {\n    pub text: String,\n    pub truncated: bool,\n}'),
  'foreground_stdout_spill_none':has(sandbox,'stdout_spill: None'),
  'foreground_stderr_spill_none':has(sandbox,'stderr_spill: None'),
  'background_spill_none':has(sandbox,'spill_path: None'),
 },
 'JOBS-OUTPUT-CONCURRENCY':{
  'job_output_marked_concurrency_safe':has(jobsf,'is_concurrency_safe: Some(Arc::new(|_| true)),\n        execute: Arc::new(move |args, exec| {\n            let jobs = jobs.clone();\n            let controller = controller.clone();\n            Box::pin(async move {\n                let parsed = tj::parse_job_output_args'),
 },
 'JOBS-WAITER-LEAK':{
  'wait_pinned':has(execute,'tokio::pin!(wait);'),
  'user_steered_returns_before_wait_cleanup':has(execute,'if released {\n        controller.lock().unwrap().begin_released_read(id);\n        return Ok(WaitRelease::UserSteered);'),
  'registry_cleanup_inside_wait_future':has(registry,'job.waiter_ids.remove(&waiter_id);'),
  'facade_wait_has_no_cancellation_argument':has(jobsf,'.wait(&jid(id), timeout_ms, sid(caller).as_ref())'),
 },
 'JOBS-ERROR-IDENTITY':{
  'read_error_message_only':has(jobsf,'.map_err(|error| error.message)'),
  'all_nonrequested_kill_mapped_already_finished':has(jobsf,'Ok(jobs_local::KillResult::Requested) => ToolKillResult::Requested,\n            _ => ToolKillResult::AlreadyFinished,'),
 },
 'JOBS-COMPLETION-BUSY-CLASSIFICATION':{
  'idle_from_empty_inboxes':has(jobsf,'let idle = agent.inbox_state().next_turn.is_empty() && agent.inbox_state().next_step.is_empty();'),
 },
 'PROC-KILL-ESCALATION':{
  'immediate_process_group_sigkill':has(local,'kill_process_group(group, Signal::KILL)'),
  'no_sigterm_in_file':lacks(local,'Signal::TERM'),
 },
 'JOBS-OWNER-REGISTRY-CAPTURE':{
  'agents_captured_once_at_apply':has(jobsf,'let agents = ctx.get::<LiveAgentRegistry>("agents");') and has(jobsf,'JobsService::new(self.0, agents, Some(ctx.weak_services()))'),
  'required_services_returns_empty':has(jobsf,'fn required_services(&self) -> &[String] {\n        &[]\n    }'),
  'lazy_oracle_style_lookup_absent':lacks(jobsf,'selfCtx.get') and has(jobsf,'ctx.get::<LiveAgentRegistry>("agents")'),
 },
}
static_defects=[]
for k,v in checks.items():
 if all(v.values()): static_defects.append(k)
oracle_files=['packages/shell/tool-bash/src/index.ts','packages/jobs/tool-jobs/src/index.ts','packages/jobs/jobs-local/src/index.ts','packages/subprocess/subprocess-local/src/spawn.ts','packages/subprocess/subprocess/src/types.ts','packages/shell/bash-local/src/index.ts','packages/shell/shell-env/src/index.ts','packages/session/working-directory/src/index.ts']
oracle_hashes={}
for p in oracle_files:
 data=(Path(ORACLE)/p).read_bytes(); oracle_hashes[p]=hashlib.sha256(data).hexdigest()
out={'candidate_commit':COMMIT,'fleet57_baseline_commit':OLD,'oracle_commit':subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD']).decode().strip(),'candidate_file_sha256':{p:sha(src[p]) for p in files},'fleet57_comparison':{'unchanged_relevant_files':unchanged,'changed_relevant_files':changed,'missing_in_baseline':missing},'oracle_file_sha256':oracle_hashes,'checks':checks,'static_defects_confirmed':static_defects,'desktop_composition_files_changed':[p for p in changed if p.startswith('rust/apps/')],'positive_static_rows':{'timeout_promotion':has(sandbox,'wait_on_bash_job') and has(sandbox,'promote_on_timeout'),'process_group_signaled':has(local,'kill_process_group(group, Signal::KILL)'),'terminal_outcome_detail':has(sandbox,'fn bash_job_outcome') and has(sandbox,'signal:'),'desktop_profile_tooling_still_wired':has('rust/apps/dsh/src/desktop_remote.rs','ProfileTooling') and has('rust/apps/dsh/src/desktop_remote.rs','profile_tooling')}}
(ART/'static-analysis.json').write_text(json.dumps(out,indent=2)+'\n')
(ART/'relevant-diff-from-fleet57-static.txt').write_text('UNCHANGED\n'+'\n'.join(unchanged)+'\n\nCHANGED\n'+'\n'.join(changed)+'\n')
print(json.dumps({'static_defects_confirmed':static_defects,'changed':changed},indent=2))
