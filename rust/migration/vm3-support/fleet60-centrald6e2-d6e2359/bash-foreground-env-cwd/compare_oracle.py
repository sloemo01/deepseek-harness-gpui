#!/usr/bin/env python3
"""Mechanical exact-candidate/oracle comparison for fleet60 bash-foreground-env-cwd."""
import json, subprocess
from pathlib import Path
from datetime import datetime,timezone
RUST=Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=Path('/Users/devin/repos/deepseek-harness')
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/bash-foreground-env-cwd')
CANDIDATE='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
def gitshow(path): return subprocess.check_output(['git','-C',str(RUST),'show',f'{CANDIDATE}:{path}'],text=True)
def blob(path):
 p=subprocess.run(['git','-C',str(RUST),'rev-parse',f'{CANDIDATE}:{path}'],text=True,capture_output=True)
 return p.stdout.strip()
def main():
 sf=gitshow('rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs')
 bs=gitshow('rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs')
 se=gitshow('rust/crates/shell/shell-env/src/units/u114a/mod.rs')
 sp=gitshow('rust/crates/subprocess/subprocess/src/execution.rs')
 oi=(ORACLE/'packages/shell/tool-bash/src/index.ts').read_text()
 orr=(ORACLE/'packages/shell/tool-bash/src/render.ts').read_text()
 ose=(ORACLE/'packages/shell/shell-env/src/index.ts').read_text()
 owd=(ORACLE/'packages/session/working-directory/src/index.ts').read_text()
 obl=(ORACLE/'packages/shell/bash-local/src/index.ts').read_text()
 ost=(ORACLE/'packages/subprocess/subprocess/src/types.ts').read_text()
 promote='Timeout in milliseconds. The executor applies its configured default and cap; on expiry the command moves to the background as a job instead of being killed.'
 kill='Timeout in milliseconds. The executor applies its configured default and cap, and kills the command on expiry.'
 bg='Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.'
 checks={
  'cwd':{
   'oracle_injects_workingDirectory':"export const inject = ['tools', 'shell', 'systemPrompt', 'shellEnv', 'workingDirectory']" in oi,
   'oracle_awaits_ensure':'await ctx.workingDirectory.ensure(exec.agent, exec.signal)' in oi,
   'oracle_ensure_projection_validation':'workingDirectoryProjectionHandle.stateOf' in owd and 'WORKING_DIRECTORY_UNAVAILABLE' in owd,
   'candidate_mentions_workingDirectory':'workingDirectory' in sf or 'working_directory' in sf,
   'candidate_uses_immutable_header_cwd':'agent.header().cwd.clone()' in sf,
   'candidate_has_no_ensure_call':'.ensure(' not in sf,
  },
  'env':{
   'oracle_profile_facts':'values[DSH_PROFILE_KEY] = profile.name' in ose and 'values[DSH_INSTALL_DIR_KEY] = dirname(profile.installAnchor)' in ose,
   'oracle_node_fact':'values[DSH_NODE_EXECUTABLE_KEY] = process.execPath' in ose,
   'candidate_collector_can_write_profile':'DSH_PROFILE_KEY' in se and 'DSH_INSTALL_DIR_KEY' in se,
   'candidate_sets_profile_none':'profile: None' in sf,
   'candidate_sets_node_executable_none':'node_executable: None' in sf,
  },
  'spill':{
   'oracle_types_have_spillPath':'spillPath' in ost,
   'oracle_bash_local_requests_spill':'spill:' in obl and 'maxBytes' in obl,
   'oracle_renderer_uses_spillPath':'output.spillPath' in orr,
   'candidate_outputread_has_spill_path':'spill_path' in sp or 'spillPath' in sp,
   'candidate_collected_output_has_spill':'spill' in bs[bs.index('pub struct CollectedOutput'):bs.index('pub struct BashRunResult')],
   'candidate_hardcodes_stdout_spill_none':'stdout_spill: None' in sf,
   'candidate_hardcodes_stderr_spill_none':'stderr_spill: None' in sf,
   'candidate_job_read_hardcodes_spill_none':'spill_path: None' in sf,
  },
  'schema_text':{
   'oracle_promote_literal':promote in oi,
   'candidate_promote_literal':promote in sf,
   'promote_exact':promote in oi and promote in sf,
   'oracle_kill_literal':kill in oi,
   'candidate_kill_literal':kill in sf,
   'kill_exact':kill in oi and kill in sf,
   'oracle_background_literal':bg in oi,
   'candidate_background_literal':bg in sf,
   'background_exact':bg in oi and bg in sf,
   'oracle_exitcode_integer_null':"exitCode: { required: true, oneOf: [{ type: 'integer' }, { type: 'null' }] }" in oi,
   'candidate_exitcode_number_null':'"exitCode": { "oneOf": [{ "type": "number" }, { "type": "null" }] }' in sf,
   'oracle_dynamic_jobs_registration':'ctx.inject([\'jobs\']' in oi and 'foregroundOnly = ctx.tools.register(bashTool(undefined))' in oi,
   'candidate_static_single_registration':'let jobs = ctx.get::<JobsService>("jobs");' in sf and 'let registration = tools' in sf,
  },
  'null_exit_text':{
   'oracle_interpolates_exitCode':'[exit code: ${result.exitCode}]' in orr,
   'candidate_null_uses_unwrap_or_default':'.and_then(Value::as_i64)\n                .unwrap_or_default()' in sf,
   'candidate_null_predicate':'value.get("exitCode").and_then(Value::as_i64) != Some(0)' in sf,
  }
 }
 summary={
  'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),
  'candidate_commit':CANDIDATE,
  'oracle_commit':subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'],text=True).strip(),
  'candidate_blobs':{p:blob(p) for p in ['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs','rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs','rust/crates/subprocess/subprocess/src/execution.rs','rust/crates/shell/shell-env/src/units/u114a/mod.rs']},
  'checks':checks,
  'defect_entailment':{
   'BASH-CWD-PROJECTION':checks['cwd']['oracle_injects_workingDirectory'] and not checks['cwd']['candidate_mentions_workingDirectory'] and checks['cwd']['candidate_uses_immutable_header_cwd'],
   'BASH-ENV-BUILTINS':checks['env']['candidate_sets_profile_none'] and checks['env']['candidate_sets_node_executable_none'],
   'BASH-SPILL-LOSS':checks['spill']['candidate_hardcodes_stdout_spill_none'] and checks['spill']['candidate_hardcodes_stderr_spill_none'] and not checks['spill']['candidate_outputread_has_spill_path'],
   'BASH-TIMEOUT-SCHEMA-TEXT':checks['schema_text']['candidate_exitcode_number_null'] and checks['schema_text']['oracle_exitcode_integer_null'],
   'BASH-NULL-EXIT-TEXT':checks['null_exit_text']['candidate_null_uses_unwrap_or_default'] and checks['null_exit_text']['oracle_interpolates_exitCode'],
  }
 }
 (ART/'mechanical-oracle-comparison.json').write_text(json.dumps(summary,indent=2)+'\n')
 print(json.dumps({'ok':True,'defect_entailment':summary['defect_entailment']},indent=2))
if __name__=='__main__': main()
