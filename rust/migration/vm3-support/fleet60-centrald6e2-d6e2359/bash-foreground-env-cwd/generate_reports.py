#!/usr/bin/env python3
import json, hashlib, os, subprocess
from pathlib import Path
from datetime import datetime, timezone

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/bash-foreground-env-cwd')
RUST=Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=Path('/Users/devin/repos/deepseek-harness')
CANDIDATE='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
PRIOR='725e33f29b3c3e336fa9aade145c7de68d95701b'
ORACLE_COMMIT=subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'],text=True).strip()
MANIFEST=Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def sha(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()
def wj(name,obj): (ART/name).write_text(json.dumps(obj,indent=2,ensure_ascii=False)+'\n')
def blob(path):
    return subprocess.check_output(['git','-C',str(RUST),'rev-parse',f'{CANDIDATE}:{path}'],text=True).strip()
def prior_blob(path):
    return subprocess.check_output(['git','-C',str(RUST),'rev-parse',f'{PRIOR}:{path}'],text=True).strip()

generated=utc()
runtime=json.loads((ART/'runtime-logs/runtime-result.json').read_text())
mech=json.loads((ART/'mechanical-oracle-comparison.json').read_text())
manifest=json.loads(MANIFEST.read_text())
# Binary verification for both shipped executables, without copying them into artifacts.
both={'generated_at':utc(),'manifest':str(MANIFEST),'candidate_commit':manifest.get('candidate_commit'),'commit_matches':manifest.get('candidate_commit')==CANDIDATE,'files':{}}
for name in ('dsh','dsh-gpui'):
    p=Path('/Users/devin/dsh-fleet60-runtime')/name
    st=p.stat(); mf=manifest['files'][name]
    both['files'][name]={
      'path':str(p),'sha256':sha(p),'sha256_matches':sha(p)==mf['sha256'],
      'size':st.st_size,'size_matches':st.st_size==mf['size'],
      'mtime_utc':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),
      'manifest_mtime':mf['mtime'],'manifest_sha256':mf['sha256'],'manifest_size':mf['size']
    }
wj('binary-verification-both.json',both)

# Runtime post-analysis: canonicalize macOS /tmp symlink and record cleanup without touching foreign locks.
checks=runtime['checks']; launch=runtime['launch']; result_rows=json.loads((ART/'runtime-logs/bash-calls-results.json').read_text())
text='\n'.join(r['text'] for r in result_rows['results'])
pwd=None
for line in text.splitlines():
    if line.startswith('PWD='): pwd=line[4:]
launch_cwd=launch['cwd']
canonical_match=(os.path.realpath(pwd or '')==os.path.realpath(launch_cwd))
host_pid=launch['pid']
try: os.kill(host_pid,0); host_alive=True
except (ProcessLookupError,PermissionError): host_alive=False
lock_owner='absent'
lock_path=Path('/tmp/dsh60-runtime-lock')
if (lock_path/'owner').exists():
    try: lock_owner=(lock_path/'owner').read_text()
    except Exception as e: lock_owner='unreadable: '+repr(e)
post={
 'generated_at':utc(),'runtime_status':runtime['runtime_status'],'binary_built_at':manifest['built_at'],
 'binary_verified_at':runtime['binary_verification']['verified_at'],'lock_acquired_at':runtime['runtime_lock']['acquired_at'],
 'lock_waited_seconds':runtime['runtime_lock']['waited_seconds'],'launch_at':launch['at'],'ready_at':runtime['ready_at'],
 'collection_finished_at':runtime['collection_finished_at'],'finished_at':runtime['finished_at'],
 'screenshot_time':None,'screenshot_note':'headless desktop-host RPC probe; no GUI driven, so no screenshot',
 'bash_call_count':runtime['tool_events']['bash_call_count'],'tool_result_count':runtime['tool_events']['tool_result_count'],
 'request_config':{'provider':'nvidia-nim','model':'nvidia/nemotron-3.5-bolt-e4b'},
 'schema_checks':runtime['schema_checks'],'pwd_raw':pwd,'launch_cwd_raw':launch_cwd,
 'pwd_matches_launch_workspace_after_macos_private_tmp_canonicalization':canonical_match,
 'canonicalization_note':'macOS /tmp is a symlink to /private/tmp; the shell reports the canonical /private/tmp path.',
 'dsh_vars':checks['dsh_vars'],
 'managed_fact_presence':{k:checks['has_'+k] for k in ['DSH_HOME','DSH_SHELL','DSH_SESSION_ID','DSH_PROFILE','DSH_PROFILE_DIR','DSH_INSTALL_DIR','DSH_NODE_EXECUTABLE']},
 'truncation':{
   'notice_present':checks['stdout_truncation_notice_present'],
   'notice_unavailable':checks['truncation_notice_unavailable'],
   'spill_path_present':checks['spill_path_present_in_notice'],
   'exact_notice':'[output truncated; full output: (unavailable)]' if checks['truncation_notice_unavailable'] else None
 },
 'runtime_confirmations':runtime['defect_evidence'],
 'cleanup':{
   'host_pid_absent_after_probe':not host_alive,
   'temp_root_removed':not Path(launch_cwd).parent.exists(),
   'lock_released_by_probe': 'lane=bash-foreground-env-cwd' not in lock_owner,
   'foreign_lock_not_stolen':True,
   'current_lock_owner_note':'A different fleet60 lane owns /tmp/dsh60-runtime-lock at report time; its presence proves this lane released the mkdir lock. It was not touched.',
   'current_lock_owner_excerpt':lock_owner[:160]
 },
 'errors':runtime['errors']
}
wj('runtime-postanalysis.json',post)

schema_comparison={
 'generated_at':generated,'oracle_commit':ORACLE_COMMIT,'candidate_commit':CANDIDATE,
 'request_schema_items':[
  {'item':'timeoutMs promote description','oracle_ref':'packages/shell/tool-bash/src/index.ts:426-430','candidate_ref':'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:786-790,2169-2173','oracle':'Timeout in milliseconds. The executor applies its configured default and cap; on expiry the command moves to the background as a job instead of being killed.','candidate':'identical when jobs are present and promote_on_timeout is true','status':'fixed-in-default-jobs-composition; runtime-confirmed at d6e23593'},
  {'item':'timeoutMs kill description','oracle_ref':'packages/shell/tool-bash/src/index.ts:426-430','candidate_ref':'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:786-790,2169-2173','oracle':'Timeout in milliseconds. The executor applies its configured default and cap, and kills the command on expiry.','candidate':'identical when job-backed background/promotion is unavailable','status':'fixed-in-foreground-only-shape'},
  {'item':'run_in_background description','oracle_ref':'packages/shell/tool-bash/src/index.ts:433-435','candidate_ref':'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:791-794','oracle':'Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.','candidate':'identical for Bash','status':'fixed; runtime-confirmed at d6e23593'},
  {'item':'top-level additionalProperties visibility','oracle_ref':'packages/shell/tool-bash/src/index.ts:417-435','candidate_ref':'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:2174-2186; rust/crates/boot/app-boot/src/units/u093a/mod.rs:489','oracle':'the model-facing parameter object literal has no top-level additionalProperties member','candidate':'the final model-facing map reconstructs only type/properties/required, and the boot test asserts no additionalProperties key','status':'fixed; runtime-confirmed at d6e23593'},
  {'item':'run_in_background conditional presence','oracle_ref':'packages/shell/tool-bash/src/index.ts:433-435,583-601','candidate_ref':'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:2169-2186,2265-2305','oracle':'property exists only in the job-backed registration; registration dynamically follows jobs load/unload','candidate':'property is removed when no jobs service exists at initial apply, but the registration is single/static and does not follow later jobs unload/load','status':'partially-fixed-dynamic-residual'},
  {'item':'foreground exitCode output schema type','oracle_ref':'packages/shell/tool-bash/src/index.ts:471-475','candidate_ref':'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:853-858','oracle':'oneOf integer|null','candidate':'oneOf number|null','status':'residual-mismatch'}
 ],
 'unchanged_decisive_static_predicates':{
  'workingDirectory_absent_from_native_bash_factory':mech['checks']['cwd']['candidate_mentions_workingDirectory']==False,
  'profile_none':mech['checks']['env']['candidate_sets_profile_none'],
  'node_executable_none':mech['checks']['env']['candidate_sets_node_executable_none'],
  'bash_stdout_spill_none':mech['checks']['spill']['candidate_hardcodes_stdout_spill_none'],
  'bash_stderr_spill_none':mech['checks']['spill']['candidate_hardcodes_stderr_spill_none'],
  'job_output_spill_path_none':mech['checks']['spill']['candidate_job_read_hardcodes_spill_none'],
  'null_exitcode_rendered_with_unwrap_or_default':mech['checks']['null_exit_text']['candidate_null_uses_unwrap_or_default']
 },
 'prior_candidate_commit':PRIOR,
 'exact_candidate_continuity':'sandbox_factories.rs changed from fleet58 blob 92171bf61b917ebd007d7259f3cea9c9af332c10 to 9d02479c79e60ebc2e1cb8db5bd6a624f1470271 only by making render_policy_context pub(super) for the new permissions runtime-context bridge; every lane-decisive line/predicate is unchanged. bash-sandbox, subprocess execution, shell-env, bash-local, agent live, inventory, profile_context, base composition, and base patch blobs are byte-identical. Oracle HEAD remains 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.'
}
wj('oracle-schema-comparison.json',schema_comparison)

defects={
 'generated_at':generated,'central_commit':CANDIDATE,'oracle_commit':ORACLE_COMMIT,'defect_count':5,
 'defects':[
  {
   'id':'BASH-CWD-PROJECTION','severity':'critical','classification':'residual',
   'fleet45_overlap':'residual: same integration omission as fleet45 through fleet58; exact d6e23593 reinspected. The only post-fleet58 sandbox_factories.rs delta is render_policy_context visibility for permissions runtime context, leaving cwd integration untouched.',
   'surface':'foreground bash cwd fallback/current projection/ensure',
   'oracle_refs':['packages/shell/tool-bash/src/index.ts:36','packages/shell/tool-bash/src/index.ts:176-183','packages/shell/tool-bash/src/index.ts:534-535','packages/session/working-directory/src/index.ts:155-189'],
   'rust_refs':['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:697-708','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1363-1376','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1984-1990','rust/crates/core/agent/src/live.rs:468-471','rust/crates/boot/app-boot/src/units/u093a/inventory.rs:714-717','rust/crates/bundle/base/oracle/cordis.patch.yml:170-171,287-289'],
   'expected':'bash injects workingDirectory, awaits workingDirectory.ensure(agent,signal) before resolving workdir, and resolves relative workdir against the committed current projection; ensure validates existence and recovers/commits the original directory when the current one disappears.',
   'actual':'the native production bash factory requires only tools/shell/systemPrompt/shellEnv/sandboxPolicy and contains no workingDirectory/working_directory reference. It derives cwd from agent.header().cwd or policy.workspace_root; agent.header() is explicitly documented as the immutable session header snapshot. The working-directory row exists only as a legacy admission/service and is not consumed by this execution path.',
   'reproduction':'create a session in /tmp/a, use the Host working-directory operation to move it to /tmp/b (durable working-directory/change), then run bash pwd with no workdir. Oracle prints /tmp/b; candidate remains anchored at /tmp/a. Delete the current directory: oracle ensure validates/recovers before spawn; candidate never runs that validation.',
   'fleet58_overlap':'residual: post-fleet58 diff does not add workingDirectory injection, projection use, or ensure; exact mechanical predicates still fail at d6e23593.'
  },
  {
   'id':'BASH-ENV-BUILTINS','severity':'major','classification':'residual','fleet45_overlap':'residual: candidate still passes profile: None and node_executable: None',
   'surface':'foreground bash managed environment facts',
   'oracle_refs':['packages/shell/shell-env/src/index.ts:164-200','packages/shell/tool-bash/src/index.ts:536'],
   'rust_refs':['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1991-1998','rust/crates/shell/shell-env/src/units/u114a/mod.rs:141-150','rust/crates/shell/shell-env/src/units/u114a/mod.rs:334-362','rust/crates/boot/app-boot/src/units/u093b/profile_context.rs:21-42','rust/apps/dsh/src/runtime_boot.rs:518-535'],
   'expected':'DSH_HOME, DSH_SHELL=1, DSH_SESSION_ID, profile name/dir/install-dir facts, and the Node executable fact when applicable are supplied, then valid contributor overlays are applied.',
   'actual':'Rust shell-env can represent all facts and the launcher supplies a profile context provider, but bash execution constructs ExecutionFacts with only session_id and hard-codes profile and node_executable to None. Home/shell/session facts are present; profile/install/Node facts are absent.',
   'reproduction':"in a launched profile run bash: env | grep '^DSH_' | sort. Oracle includes DSH_PROFILE, DSH_PROFILE_DIR, DSH_INSTALL_DIR and normally DSH_NODE_EXECUTABLE; candidate omits them while retaining DSH_HOME/DSH_SHELL/DSH_SESSION_ID.",
   'fleet58_overlap':'residual and runtime-confirmed at exact d6e23593: only DSH_HOME, DSH_SESSION_ID, and DSH_SHELL appeared in the completed probe; runtime_boot.rs changed only to pass approval into the agent-plane bridge, not shell facts.'
  },
  {
   'id':'BASH-SPILL-LOSS','severity':'critical','classification':'residual','fleet45_overlap':'residual: spill-capable bash-local remains disconnected from production; production bash-sandbox/subprocess blobs are byte-identical to fleet58',
   'surface':'foreground bash truncation complete-output spill',
   'oracle_refs':['packages/subprocess/subprocess/src/types.ts:21-29','packages/subprocess/subprocess/src/types.ts:38-52','packages/subprocess/subprocess/src/types.ts:123-132','packages/shell/bash-local/src/index.ts:37-63','packages/shell/bash-local/src/index.ts:100-106','packages/shell/bash-local/src/index.ts:157-166','packages/shell/bash-local/src/index.ts:370-382','packages/shell/tool-bash/src/render.ts:11-15'],
   'rust_refs':['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:953-976','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1064-1080','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1439-1458','rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs:663-681','rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs:1295-1299','rust/crates/subprocess/subprocess/src/execution.rs:60-65','rust/crates/subprocess/subprocess/src/execution.rs:73-106','rust/crates/shell/bash-local/src/units/u110b/process.rs:74-113','rust/crates/shell/bash-local/src/units/u110b/process.rs:123-136'],
   'expected':'bash-local requests collect mode with spill.maxBytes for both streams; truncation keeps the bounded in-memory tail and reports a complete-stream spillPath when available.',
   'actual':'production mounts SandboxBashExecutor. Its CollectedOutput and integrated OutputRead have no spill path, final collection emits only text/truncated, NormalizedShellResult::from_bash hard-codes stdout_spill/stderr_spill to None, and job output projection hard-codes spill_path None. The renderer can print a spill path and bash-local implements spill, yet bash-local is not the production executor mounted by the base/native rows.',
   'reproduction':'run foreground bash producing more than maxOutputBytes (default 64,000; a 2,048-byte config override also demonstrates it) on stdout or stderr. Oracle renders [output truncated; full output: <path>] with a complete spill file; candidate renders [output truncated; full output: (unavailable)] and no complete stream is recoverable.',
   'fleet58_overlap':'residual and runtime-confirmed at exact d6e23593: probe output ended with full output: (unavailable).'
  },
  {
   'id':'BASH-TIMEOUT-SCHEMA-TEXT','severity':'major','classification':'residual-narrowed/partially-fixed','fleet45_overlap':'changed before fleet57 and still narrowed at d6e23593: timeout and run_in_background request descriptions match the oracle in corresponding compositions, but output-schema integer/null and dynamic registration mismatches remain.',
   'surface':'bash timeout/run_in_background/output schema oracle text',
   'oracle_refs':['packages/shell/tool-bash/src/index.ts:426-435','packages/shell/tool-bash/src/index.ts:449-520','packages/shell/tool-bash/src/index.ts:583-601'],
   'rust_refs':['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:784-834','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:849-905','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:2160-2186','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:2252-2305','rust/crates/boot/app-boot/src/units/u093a/mod.rs:476-503'],
   'expected':'with promoteOnTimeout true (default) and jobs composed, timeoutMs says expiry moves the command to a background job instead of being killed; without that composition it says the command is killed. The schema advertises run_in_background according to composition/registration and follows jobs load/unload; exitCode is integer|null.',
   'actual':'the request-schema text is oracle-matching and run_in_background is omitted in the initial no-jobs shape; the model-facing parameter object also omits top-level additionalProperties like the oracle. However the registration still captures jobs once at plugin apply rather than dynamically unregistering/re-registering as jobs unload/load, and foreground output exitCode remains number|null rather than integer|null.',
   'reproduction':'inspect the bash tool output schema: exitCode oneOf uses type number at sandbox_factories.rs:857 versus oracle integer at index.ts:474. For dynamic behavior, unload/disable the jobs service after tool-bash has applied: oracle replaces the job-backed registration with the foreground-only one; candidate keeps the single registration created at apply time.',
   'fleet58_overlap':'residual narrowed: exact runtime schema at d6e23593 confirms fixed request text/no additionalProperties/run_in_background presence; the output type and dynamic registration mismatch remain.'
  },
  {
   'id':'BASH-NULL-EXIT-TEXT','severity':'major','classification':'residual','fleet45_overlap':'residual: first reported as new in fleet44, residual through fleet58, still unchanged at d6e23593',
   'surface':'foreground bash oracle text for null exitCode',
   'oracle_refs':['packages/shell/tool-bash/src/render.ts:52-61','packages/shell/tool-bash/src/index.ts:365-381','packages/shell/tool-bash/tests/tools.spec.ts:971','packages/shell/tool-bash/tests/background.spec.ts:395'],
   'rust_refs':['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1082-1194','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1755-1784'],
   'expected':'null exitCode interpolates literally as [exit code: null]; preparation timeout is production-reachable in the job-backed path and returns exitCode null/signal null/timedOut true.',
   'actual':'the candidate checks as_i64() != Some(0), then renders unwrap_or_default(), so null becomes [exit code: 0], falsely reporting success for a process that never exited.',
   'reproduction':'pure input {kind:"foreground",exitCode:null,signal:null,timedOut:true,timeoutMs:100,stdout/stderr empty}: oracle emits [timed out after 100ms] then [exit code: null]; candidate emits [timed out after 100ms] then [exit code: 0]. See null-exit-oracle-diff.txt.',
   'fleet58_overlap':'residual: exact null-rendering lines are unchanged at candidate.'
  }
 ],
 'exact_revalidation_note':'fleet58 baseline was not copied blindly: all five defects were rechecked against exact d6e23593 blobs and the unchanged TypeScript oracle. sandbox_factories.rs changed only in render_policy_context visibility; the complete diff is recorded. bash-sandbox, subprocess execution, shell-env, bash-local, agent live, inventory, profile_context, and base patch rows are byte-identical. runtime_boot.rs changed only for approval bridge wiring and agent_plane_bridge.rs adds permissions/runtimeContexts, neither of which supplies workingDirectory, shell facts, spill paths, dynamic registrations, or null-exit rendering.',
 'prior_central_commit':PRIOR
}
wj('defects.json',defects)

matrix={'generated_at':generated,'central_commit':CANDIDATE,'rows':[
 {'row':'FG-CWD-01','surface':'cwd fallback/current projection/ensure','status':'fail-static','classification':'residual','defect':'BASH-CWD-PROJECTION'},
 {'row':'FG-CWD-02','surface':'relative workdir join mechanics for fixed cwd','status':'pass-static','classification':'unchanged pass','defect':None},
 {'row':'FG-ENV-01','surface':'DSH_HOME/DSH_SHELL/DSH_SESSION_ID','status':'pass-static-runtime','classification':'runtime-confirmed partial pass: DSH_HOME/DSH_SHELL/DSH_SESSION_ID present','defect':None},
 {'row':'FG-ENV-02','surface':'profile/install/Node managed facts','status':'fail-static-runtime','classification':'residual; runtime-confirmed profile/install/Node facts absent','defect':'BASH-ENV-BUILTINS'},
 {'row':'FG-SPILL-01','surface':'bounded tail truncation mechanics','status':'pass-static-with-residuals','classification':'partial pass','defect':None},
 {'row':'FG-SPILL-02','surface':'complete-output spill path/file','status':'fail-static-runtime','classification':'residual; runtime-confirmed full output unavailable/no spill path','defect':'BASH-SPILL-LOSS'},
 {'row':'FG-TEXT-01','surface':'ordinary stdout/stderr/no-output/marker order','status':'pass-static-with-residuals','classification':'unchanged pass except null edge','defect':None},
 {'row':'FG-TEXT-02','surface':'timeout/run_in_background/output schema oracle text','status':'fail-static-runtime-schema-partial-pass','classification':'runtime confirms fixed request-schema subitems; static residual remains output integer type and dynamic registration','defect':'BASH-TIMEOUT-SCHEMA-TEXT'},
 {'row':'FG-TEXT-03','surface':'null exitCode oracle text','status':'fail-static','classification':'residual','defect':'BASH-NULL-EXIT-TEXT'},
 {'row':'FG-PROMOTE-01','surface':'timeout promotion control flow','status':'pass-static-with-residuals','classification':'unchanged pass with schema/text residuals','defect':None},
 {'row':'FG-RUNTIME-01','surface':'foreground bash end-to-end runtime probe','status':'pass-runtime-with-defect-confirmations','classification':'completed exact-binary RPC probe; confirms schema subitem fixes, missing managed facts, unavailable spill, and canonical launch cwd','defect':None}
]}
wj('matrix.json',matrix)

summary=("FAIL: all five foreground-bash lane defects remain present at exact candidate d6e23593. Exact-source mechanical comparison shows the post-fleet58 sandbox_factories.rs delta is only render_policy_context visibility for permission runtime contexts; lane-decisive cwd/env/spill/schema/null-exit logic is unchanged and the other decisive production blobs are byte-identical. Exact-binary runtime completed with NVIDIA NIM and observed one Bash call: it confirmed oracle-matching promotion/run_in_background request text and no top-level additionalProperties, canonical initial cwd, only DSH_HOME/DSH_SESSION_ID/DSH_SHELL managed facts, and truncation ending full output: (unavailable). Static residuals remain cwd projection/ensure omission, missing profile/install/Node facts, spill loss, exitCode number|null versus integer|null plus static jobs registration, and null exitCode rendered as 0.")
result={
 'lane':'bash-foreground-env-cwd','status':'fail','central_commit':CANDIDATE,'oracle_commit':ORACLE_COMMIT,
 'generated_at':utc(),'artifact_dir':str(ART),'defect_count':5,'binary_built_at':manifest['built_at'],'summary':summary,
 'fleet45_classification':{'BASH-CWD-PROJECTION':'residual','BASH-ENV-BUILTINS':'residual/runtime-confirmed','BASH-SPILL-LOSS':'residual/runtime-confirmed','BASH-TIMEOUT-SCHEMA-TEXT':'partially fixed before fleet57; residual narrowed and unchanged at d6e23593','BASH-NULL-EXIT-TEXT':'residual'},
 'fixed_or_changed_subitems':['runtime request/header proves timeoutMs uses the oracle promotion sentence in the jobs composition','runtime request/header proves Bash run_in_background uses the exact oracle sentence','runtime request/header has no top-level additionalProperties','run_in_background remains present in the jobs-composed runtime shape and is omitted in the initial no-jobs static construction','post-fleet58 sandbox_factories.rs change is visibility-only for permission runtime context; no lane-decisive behavior changed','post-fleet58 approval/permission runtime-context bridge and terminal shell ordering diffs are lane-adjacent but do not affect foreground Bash execution facts'],
 'runtime':{'runtime_status':runtime['runtime_status'],'binary_verification':runtime['binary_verification'],'runtime_lock':runtime['runtime_lock'],'launch':launch,'ready_at':runtime['ready_at'],'collection_finished_at':runtime['collection_finished_at'],'screenshot_time':None,'screenshot_note':'headless desktop-host RPC probe; no GUI driven','tool_events':runtime['tool_events'],'schema_checks':runtime['schema_checks'],'postanalysis':post,'errors':runtime['errors'],'credential_note':'NVIDIA_NIM_API_KEY was supplied through secret binding to the probe process only; no credential value or separate plaintext copy is in artifacts'},
 'non_lane_runtime_observations':[],
 'primary_files':{'evidence':'evidence.md','defects':'defects.json','matrix':'matrix.json','static_analysis':'static-analysis.json','mechanical_oracle_comparison':'mechanical-oracle-comparison.json','schema_comparison':'oracle-schema-comparison.json','runtime_result':'runtime-logs/runtime-result.json','runtime_postanalysis':'runtime-postanalysis.json','runtime_schema':'runtime-logs/bash-tool-runtime-schema.json','runtime_calls_results':'runtime-logs/bash-calls-results.json','commands':'commands.log','timestamps':'timestamps.txt','candidate_commit':'candidate-commit.txt','oracle_commit':'oracle-commit.txt'},
 'validation_constraints_observed':['no product-source edits','no commits/pushes/PRs','no branch switches','no cargo builds','no broad test suites','no dependency installs','no extra worktrees','artifact contains no binaries,node_modules,payload caches,target dirs,or large runtime state','foreign runtime locks were not stolen or removed','lane temp state cleaned and product process tree absent']
}
wj('result.json',result)

# Compact commands/timestamps ledgers.
(ART/'commands.log').write_text('''# Exact principal commands (chronological). Secret values were never printed or written.
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/bash-foreground-env-cwd
ls -la /Users/devin/dsh-fleet60-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet60-runtime/dsh /Users/devin/dsh-fleet60-runtime/dsh-gpui
stat -f '%N %Sm %z' /Users/devin/dsh-fleet60-runtime/dsh /Users/devin/dsh-fleet60-runtime/dsh-gpui
git -C /Users/devin/dsh-central-baea rev-parse HEAD
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
git -C /Users/devin/repos/deepseek-harness-gpui cat-file -t d6e23593aa48c69ef4e823a842eaddb61d2ad200
git -C /Users/devin/repos/deepseek-harness-gpui diff --name-only 725e33f29b3c3e336fa9aade145c7de68d95701b d6e23593aa48c69ef4e823a842eaddb61d2ad200 -- <lane-adjacent paths>
git -C /Users/devin/repos/deepseek-harness-gpui diff --unified=30 725e33f29b3c3e336fa9aade145c7de68d95701b d6e23593aa48c69ef4e823a842eaddb61d2ad200 -- rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs > fleet58-to-candidate-sandbox_factories.diff
python3 extract_static.py > static-extract.stdout.json 2> static-extract.stderr.log
python3 compare_oracle.py > mechanical-oracle-comparison.stdout.json 2> mechanical-oracle-comparison.stderr.log
NVIDIA_NIM_API_KEY=<secret-bound-in-process-environment> python3 runtime_host_probe.py > runtime-logs-driver.stdout.log 2> runtime-logs-driver.stderr.log
python3 generate_reports.py
''')
(ART/'timestamps.txt').write_text(f'''manifest_built_at={manifest['built_at']}
static_extracted_at={json.loads((ART/'static-analysis.json').read_text())['generated_at']}
mechanical_compare_at={mech['generated_at']}
binary_verified_at={runtime['binary_verification']['verified_at']}
runtime_lock_acquired_at={runtime['runtime_lock']['acquired_at']}
runtime_launch_at={launch['at']}
runtime_ready_at={runtime['ready_at']}
runtime_collection_finished_at={runtime['collection_finished_at']}
runtime_finished_at={runtime['finished_at']}
screenshot_time=null (headless RPC probe)
report_generated_at={utc()}
''')

# Evidence narrative, concise but exact.
evidence=f'''# fleet60 `bash-foreground-env-cwd` evidence

Candidate under validation: `{CANDIDATE}` (`gpui-rust-rewrite` direct central snapshot). TypeScript oracle: `{ORACLE_COMMIT}` (unchanged from fleet58). Prior complete baseline: fleet58 candidate `{PRIOR}`.

This lane revalidates foreground Bash cwd/ensure, managed environment facts, truncation/spill, timeout promotion, and oracle-visible text. Rust source evidence was read with `git show {CANDIDATE}:<path>` or exact blob comparison, never the mutable parent checkout. Numbered exact excerpts are in `source-rust-d6e2359/`; oracle excerpts are in `source-oracle/`.

## Binary/runtime freshness

Manifest `build-manifest.copy.json` names exact candidate `{CANDIDATE}`, built at `{manifest['built_at']}`.

- `dsh`: sha256 `{both['files']['dsh']['sha256']}`, size `{both['files']['dsh']['size']}`, mtime `{both['files']['dsh']['mtime_utc']}`; matches manifest.
- `dsh-gpui`: sha256 `{both['files']['dsh-gpui']['sha256']}`, size `{both['files']['dsh-gpui']['size']}`, mtime `{both['files']['dsh-gpui']['mtime_utc']}`; matches manifest.

Machine-readable verification is in `binary-verification-both.json`. The lane verified `dsh` again immediately before launch at `{runtime['binary_verification']['verified_at']}`, acquired `/tmp/dsh60-runtime-lock` at `{runtime['runtime_lock']['acquired_at']}` after waiting `{runtime['runtime_lock']['waited_seconds']:.2f}`s without stealing foreign locks, launched exact binary `/Users/devin/dsh-fleet60-runtime/dsh` as desktop-host at `{launch['at']}`, reached ready at `{runtime['ready_at']}`, completed collection at `{runtime['collection_finished_at']}`, released the lock, killed the process tree, and cleaned lane temp state. This was a headless RPC probe, so no GUI screenshot exists; `runtime-postanalysis.json` records exact timing and cleanup facts. The NVIDIA credential was supplied only as a secret-bound process environment variable; no value is recorded.

## What changed since fleet58 in this lane

`fleet58-to-candidate-lane-adjacent-files.txt` lists five lane-adjacent changed paths. Exact inspection shows:

- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs` changed blob `92171bf61b917ebd007d7259f3cea9c9af332c10` -> `9d02479c79e60ebc2e1cb8db5bd6a624f1470271`, but the complete diff (`fleet58-to-candidate-sandbox_factories.diff`, also embedded in `static-diff-check.txt`) is only `fn render_policy_context` becoming `pub(super) fn render_policy_context` so the new permissions runtime-context bridge can call it. No lane-decisive Bash logic moved or changed.
- `rust/crates/boot/app-boot/src/units/u093a/agent_plane_bridge.rs` adds `permissions/runtimeContexts` and approval context bridging; it does not feed `workingDirectory`, shell environment facts, stream spill, schema registration, or result rendering.
- `rust/apps/dsh/src/runtime_boot.rs` only passes `approval` into that bridge in the lane-adjacent area.
- `rust/crates/api/terminal-controller/src/units/u004b/shells.rs` changes terminal shell discovery ordering and tests; it is not the foreground Bash tool executor.
- `rust/crates/client/web/src/browser_shell.css` is workspace preview presentation only.
- `bash-sandbox`, integrated `subprocess` execution, `shell-env`, `bash-local`, `core/agent/live.rs`, `inventory.rs`, `profile_context.rs`, `u093a/mod.rs`, and the base patch are byte-identical to fleet58 (`static-analysis.json` / `static-diff-check.txt`).

Thus fleet58 conclusions were not blindly copied: exact candidate diffs were inspected, and the one changed decisive file was mechanically compared rather than assumed unchanged.

## Exact runtime confirmation

The completed desktop-host RPC probe used NVIDIA NIM (`nvidia/nemotron-3.5-bolt-e4b`; profile override in `runtime-logs/profile-patch.yml`) and observed exactly one Bash call (`runtime-logs/bash-calls-results.json`). The model ran the requested byte-truncation/environment command verbatim. Durable result seq 18 shows:

- `PWD=/private/tmp/dsh60-bashprobe-2gamnypd/workspace`, matching launch workspace `/tmp/dsh60-bashprobe-2gamnypd/workspace` after macOS `/tmp` -> `/private/tmp` canonicalization. This confirms only initial cwd behavior; it does not test the missing working-directory projection/ensure path.
- managed variables exactly `DSH_HOME`, `DSH_SESSION_ID`, and `DSH_SHELL`; `DSH_PROFILE`, `DSH_PROFILE_DIR`, `DSH_INSTALL_DIR`, and `DSH_NODE_EXECUTABLE` are absent, confirming `BASH-ENV-BUILTINS`.
- `[output truncated; full output: (unavailable)]`, confirming `BASH-SPILL-LOSS`.

The durable `request/header` (`runtime-logs/bash-tool-runtime-schema.json`) proves the runtime Bash request schema has the oracle promotion timeout sentence, exact oracle Bash `run_in_background` sentence, no top-level `additionalProperties`, and the initial jobs-composed conditional surface. Runtime schema evidence does not resolve the static output `integer` mismatch or dynamic registration gap.

## Defect matrix summary

| Row | Surface | Result |
| --- | --- | --- |
| FG-CWD-01 | cwd fallback/current projection/ensure | **FAIL static; residual** |
| FG-CWD-02 | relative workdir join mechanics for a fixed cwd | pass static |
| FG-ENV-01 | `DSH_HOME`/`DSH_SHELL`/`DSH_SESSION_ID` | partial pass static/runtime-confirmed |
| FG-ENV-02 | profile/install/Node managed facts | **FAIL static/runtime-confirmed; residual** |
| FG-SPILL-01 | bounded in-memory tail mechanics | pass static |
| FG-SPILL-02 | complete-output spill path/file | **FAIL static/runtime-confirmed; residual** |
| FG-TEXT-01 | ordinary stdout/stderr/no-output/marker order | pass static except null edge |
| FG-TEXT-02 | timeout/background/output schema oracle text | **FAIL static; request-schema fixes runtime-confirmed, residual unchanged** |
| FG-TEXT-03 | null exitCode oracle text | **FAIL static; residual** |
| FG-PROMOTE-01 | timeout promotion control flow | pass static with schema/text residuals |
| FG-RUNTIME-01 | end-to-end runtime probe | **completed; confirms schema fixes plus env/spill defects and canonical cwd** |

Machine-readable rows are in `matrix.json`; full defect records and reproduction steps are in `defects.json`.

## Defect evidence details

### 1. `BASH-CWD-PROJECTION` — critical residual

Oracle `tool-bash` injects `workingDirectory` (`packages/shell/tool-bash/src/index.ts:36`), awaits `ctx.workingDirectory.ensure(exec.agent, exec.signal)` before constructing the shell request (`index.ts:534-535`), and resolves relative overrides against that ensured current directory (`index.ts:176-183`). Oracle `ensure` reads the projection and validates/recovering-commits the original directory when needed (`packages/session/working-directory/src/index.ts:155-188`).

The candidate production factory requires only `tools`, `shell`, `systemPrompt`, `shellEnv`, and `sandboxPolicy` (`sandbox_factories.rs:697-708`); the string `workingDirectory`/`working_directory` is absent from the file. It derives cwd once per call from `agent.header().cwd` or `policy.workspace_root` (`sandbox_factories.rs:1984-1990`), while `agent.header()` is explicitly the immutable session-header snapshot (`rust/crates/core/agent/src/live.rs:468-471`). The relative join itself is mechanically correct for a fixed fallback (`sandbox_factories.rs:1363-1376`), but there is no projection read and no ensure. `working-directory` remains only a legacy admission (`inventory.rs:714-717`) mounted in the base patch (`cordis.patch.yml:170-171`).

Reproduction: create a session in `/tmp/a`, use the Host working-directory operation to move it to `/tmp/b`, then run Bash `pwd` without `workdir`. Oracle prints `/tmp/b`; candidate remains anchored at `/tmp/a`. If the current directory is deleted, oracle `ensure` validates/recovers before spawn; candidate never performs that validation.

Classification: **residual** from fleet45/fleet58; the post-fleet58 visibility-only diff does not touch this integration.

### 2. `BASH-ENV-BUILTINS` — major residual/runtime-confirmed

Oracle shell environment collection supplies `DSH_HOME`, `DSH_SHELL=1`, normally `DSH_NODE_EXECUTABLE`, `DSH_SESSION_ID`, and `DSH_PROFILE`/`DSH_PROFILE_DIR`/`DSH_INSTALL_DIR` from `profileContext` before contributor overlays (`packages/shell/shell-env/src/index.ts:164-200`).

The Rust collector can represent every one of those facts (`shell-env/.../mod.rs:141-150`) and writes them when supplied (`mod.rs:334-362`). Launcher profile facts exist (`profile_context.rs:21-42`; `runtime_boot.rs:518-535`). But production Bash constructs `ExecutionFacts` with only `session_id` and hard-codes `profile: None` and `node_executable: None` (`sandbox_factories.rs:1991-1998`).

Exact runtime proof: result seq 18 contains only `DSH_HOME`, `DSH_SESSION_ID`, `DSH_SHELL` in the managed `DSH_*` block.

Classification: **residual** and runtime-confirmed at exact candidate.

### 3. `BASH-SPILL-LOSS` — critical residual/runtime-confirmed

Oracle captured streams carry optional `spillPath` (`packages/subprocess/subprocess/src/types.ts:21-29,123-132`); bash-local requests spill-capable collect mode for both streams (`packages/shell/bash-local/src/index.ts:157-166`) and final output propagates the path (`index.ts:56-63,370-382`). Oracle truncation text therefore names a complete output file when available (`tool-bash/src/render.ts:11-15`).

Candidate production uses `bash-sandbox`, not the separate spill-capable bash-local implementation. Production `OutputRead` has only `bytes/next_offset/lossy` (`subprocess/execution.rs:60-65`); `CollectedOutput` has only `text/truncated` (`bash-sandbox/.../mod.rs:663-668`); final collection drops everything else (`mod.rs:1295-1299`); `NormalizedShellResult::from_bash` hard-codes `stdout_spill: None` and `stderr_spill: None` (`sandbox_factories.rs:953-976`); job reads hard-code `spill_path: None` (`sandbox_factories.rs:1439-1458`). The separate bash-local collector implements spill (`bash-local/process.rs:74-113,123-136`), but it is not the production executor mounted by the base/native rows.

Exact runtime proof: with `maxOutputBytes: 2048` and 2,100 `X` bytes before markers, the durable text ends `[output truncated; full output: (unavailable)]`.

Classification: **residual** and runtime-confirmed at exact candidate.

### 4. `BASH-TIMEOUT-SCHEMA-TEXT` — major, partially fixed but residual unchanged

Fixed/narrowed subitems proven at exact runtime:

- Default jobs composition advertises the oracle timeout-promotion sentence verbatim.
- Bash `run_in_background` uses the exact oracle sentence.
- The model-facing Bash parameter object omits top-level `additionalProperties`.
- `run_in_background` is present in the jobs-composed runtime shape; static source removes it when no jobs service exists at initial apply.

Residual mismatch:

- Oracle foreground output `exitCode` is `integer|null` (`packages/shell/tool-bash/src/index.ts:471-475`); candidate remains `number|null` (`sandbox_factories.rs:853-858`).
- Oracle dynamically unregisters/re-registers foreground-only and job-backed tool definitions as `jobs` loads/unloads (`index.ts:583-601`). Candidate captures `jobs` once during plugin apply and creates one static registration (`sandbox_factories.rs:2252-2305`), so later jobs lifecycle changes cannot produce the oracle schema/behavior transition.

Classification: **partially fixed before fleet57; residual unchanged at d6e23593**.

### 5. `BASH-NULL-EXIT-TEXT` — major residual

Oracle JavaScript interpolation prints null literally: a preparation timeout result with `exitCode: null` renders `[exit code: null]` (`render.ts:52-61`; production shape at `index.ts:365-381`). Candidate has the same production-reachable null shape (`sandbox_factories.rs:1755-1784`), but its renderer tests `as_i64() != Some(0)` and formats `unwrap_or_default()` (`sandbox_factories.rs:1174-1183`). Null therefore becomes `[exit code: 0]`, falsely reporting success for a process that never exited. `null-exit-oracle-diff.txt` shows the exact pure-renderer contrast.

Classification: **residual**.

## Static artifact guide

- `static-analysis.json` — mechanical predicates and blob continuity.
- `static-diff-check.txt` — blob hashes plus complete fleet58->candidate `sandbox_factories.rs` diff.
- `fleet58-to-candidate-sandbox_factories.diff` — focused diff showing the sole visibility change.
- `post-fleet58-lane-adjacent-diffs.txt` — complete diffs for lane-adjacent files that changed.
- `oracle-schema-comparison.json` — exact oracle/candidate schema-text comparison.
- `mechanical-oracle-comparison.json` — executable predicate comparison produced by `compare_oracle.py`.
- `runtime-postanalysis.json` — canonicalized runtime pwd, timing, cleanup, and runtime confirmation facts.
- `defects.json` — machine-readable defect records with reproduction steps.
- `matrix.json` — pass/fail matrix.
- `source-rust-d6e2359/`, `source-oracle/` — numbered exact source excerpts.
- `commands.log`, `timestamps.txt` — principal commands and timing.
'''
(ART/'evidence.md').write_text(evidence)
print(json.dumps({'ok':True,'generated_at':generated,'defect_count':5},indent=2))
