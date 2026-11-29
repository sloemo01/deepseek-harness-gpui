#!/usr/bin/env python3
import json
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/bash-foreground-env-cwd')
matrix=[
 {'id':'FG-CWD-01','surface':'cwd fallback/current projection/ensure','status':'fail','classification':'residual','defect':'BASH-CWD-PROJECTION'},
 {'id':'FG-CWD-02','surface':'relative workdir join mechanics for a fixed cwd','status':'pass-static','classification':'unchanged-pass','notes':'Join shape exists at sandbox_factories.rs:1322-1335, but it is fed the wrong cwd; see FG-CWD-01.'},
 {'id':'FG-ENV-01','surface':'DSH_HOME/DSH_SHELL/DSH_SESSION_ID','status':'pass-static-with-residuals','classification':'partial-pass','notes':'shell-env collect implements these facts at shell-env mod.rs:340-346.'},
 {'id':'FG-ENV-02','surface':'profile/install/node managed facts','status':'fail','classification':'residual','defect':'BASH-ENV-BUILTINS'},
 {'id':'FG-SPILL-01','surface':'tail truncation mechanics','status':'pass-static-with-residuals','classification':'partial-pass','notes':'Bounded tail/lossy shape exists in integrated subprocess seam.'},
 {'id':'FG-SPILL-02','surface':'complete-output spill path/file for truncated output','status':'fail','classification':'residual','defect':'BASH-SPILL-LOSS'},
 {'id':'FG-TEXT-01','surface':'ordinary stdout/[stderr]/(no output)/timeout/stopped/signal/nonzero-exit ordering','status':'pass-static-with-residuals','classification':'unchanged-pass-with-residual-edge','notes':'Normal cases match; null exitCode case fails separately.'},
 {'id':'FG-TEXT-02','surface':'tool schema timeout oracle text','status':'fail','classification':'residual','defect':'BASH-TIMEOUT-SCHEMA-TEXT'},
 {'id':'FG-TEXT-03','surface':'null exitCode oracle text','status':'fail','classification':'residual','defect':'BASH-NULL-EXIT-TEXT'},
 {'id':'FG-PROMOTE-01','surface':'foreground timeout promotion control flow','status':'pass-static-with-residuals','classification':'unchanged-pass-with-residuals','notes':'Promotion path remains present; schema falsely denies it and cwd/spill residuals affect the surface.'},
]
defects=[
 {
  'id':'BASH-CWD-PROJECTION','severity':'critical','classification':'residual','fleet45_overlap':'residual: sandbox_factories.rs and inventory.rs are byte-identical between fleet45 94dca89161d346718661593dcac0d0b06be36273 and exact candidate a70f8725f89a66a9ba425bb05e98adaf4003fe28; no workingDirectory/working_directory reference exists in the bash factory',
  'surface':'foreground bash cwd/workingDirectory.ensure projection',
  'oracle_refs':['packages/shell/tool-bash/src/index.ts:36','packages/shell/tool-bash/src/index.ts:176-183','packages/shell/tool-bash/src/index.ts:534-535','packages/session/working-directory/src/index.ts:155-189'],
  'rust_refs':['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:692-703','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1322-1335','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1932-1938','rust/crates/boot/app-boot/src/units/u093a/inventory.rs:546-549'],
  'expected':'The bash tool injects workingDirectory, awaits ctx.workingDirectory.ensure(agent, signal), resolves a relative workdir against that committed current projection, and receives validation/recovery/notice behavior before running.',
  'actual':'The Rust bash factory requires only tools/shell/systemPrompt/shellEnv/sandboxPolicy, never mentions workingDirectory, derives session_cwd from immutable agent.header().cwd or policy.workspace_root, and joins relative input against that stale value. The Rust working-directory crate exists but is not consumed by this execution path.',
  'reproduction':'Create a session in /tmp/a, change its current working directory to /tmp/b through the oracle Host/SDK working-directory operation (workspace-root/change projection), then run foreground bash `pwd` without workdir. Oracle prints /tmp/b; candidate remains anchored at /tmp/a. Delete the current directory: oracle ensure validates/recovers before execution; candidate bypasses the seam.'
 },
 {
  'id':'BASH-ENV-BUILTINS','severity':'major','classification':'residual','fleet45_overlap':'residual: shell-env and sandbox_factories.rs are byte-identical at the exact candidate; profile/node facts remain hard-coded absent',
  'surface':'foreground bash managed DSH_* environment facts',
  'oracle_refs':['packages/shell/shell-env/src/index.ts:164-181','packages/shell/shell-env/src/index.ts:183-200','packages/shell/tool-bash/src/index.ts:536'],
  'rust_refs':['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1939-1946','rust/crates/shell/shell-env/src/units/u114a/mod.rs:334-377','rust/crates/boot/app-boot/src/units/u093b/profile_context.rs:21-39','rust/apps/dsh/src/runtime_boot.rs:447-450'],
  'expected':'Every shell call receives the complete trusted snapshot: DSH_HOME, DSH_SHELL=1, DSH_SESSION_ID when an agent exists, DSH_PROFILE/DSH_PROFILE_DIR/DSH_INSTALL_DIR in a launched profile, DSH_NODE_EXECUTABLE when the host supplies the Node runtime, plus valid contributors.',
  'actual':'The Rust shell-env registry can represent those facts, but the bash execution path hard-codes profile: None and node_executable: None. The launcher knows profile context and independently resolves a Node executable, so these are integration omissions.',
  'reproduction':'Run foreground bash `env | grep ^DSH_ | sort` in any launched profile. Oracle includes profile/install facts and normally the Node executable fact; candidate can supply only home/shell/session because profile and node facts are unconditionally absent.'
 },
 {
  'id':'BASH-SPILL-LOSS','severity':'critical','classification':'residual','fleet45_overlap':'residual: production executor/config/result/normalization files are byte-identical at the exact candidate; the spill-capable bash-local implementation remains off the production sandboxed bash path',
  'surface':'foreground bash truncation full-output spill recovery',
  'oracle_refs':['packages/subprocess/subprocess/src/types.ts:21-29','packages/subprocess/subprocess/src/types.ts:38-52','packages/subprocess/subprocess/src/types.ts:123-132','packages/shell/bash-local/src/index.ts:37-65','packages/shell/bash-local/src/index.ts:100-106','packages/shell/bash-local/src/index.ts:157-166','packages/shell/bash-local/src/index.ts:360-382','packages/shell/tool-bash/src/render.ts:11-15'],
  'rust_refs':['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:90-98','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:599-605','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:913-940','rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs:663-681','rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs:1295-1299','rust/crates/subprocess/subprocess/src/execution.rs:60-65','rust/crates/shell/bash-local/src/units/u110b/process.rs:57-113'],
  'expected':'bash-local requests collect mode with spill.maxBytes for both streams; truncation keeps the in-memory tail and reports a complete-stream spillPath when available.',
  'actual':'Production mounts SandboxBashExecutor, whose output/result types and integrated OutputRead have no spill path and whose config has no maxSpillBytes. NormalizedShellResult::from_bash hard-codes stdout_spill/stderr_spill to None. The newer bash-local collector implements spill, but the production factory does not mount it.',
  'reproduction':'Run foreground bash producing more than 64,000 bytes on stdout or stderr. Oracle renders `[output truncated; full output: <path>]` with a complete spill file; candidate renders `(unavailable)` and has no complete output file.'
 },
 {
  'id':'BASH-TIMEOUT-SCHEMA-TEXT','severity':'major','classification':'residual','fleet45_overlap':'residual foreground-visible schema-text mismatch; sandbox_factories.rs is byte-identical',
  'surface':'bash timeout parameter oracle text/schema truthfulness',
  'oracle_refs':['packages/shell/tool-bash/src/index.ts:426-435','packages/shell/tool-bash/src/index.ts:464-479'],
  'rust_refs':['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:767-778','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:816-817','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1337-1368','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1999-2034'],
  'expected':'With promoteOnTimeout true (the default) and jobs composed, timeoutMs says expiry moves the command to a background job instead of being killed; schema advertisement follows composition. Oracle exitCode is integer|null and run_in_background text is composition-dependent.',
  'actual':'The schema always says the executor “kills the command on expiry” even though the same implementation defaults promote_on_timeout true and contains the promotion path. run_in_background text remains non-oracle exact, and exitCode uses number rather than oracle integer; those schema-surface mismatches are folded into this defect.',
  'reproduction':'Inspect the bash tool schema in the default jobs composition. The model is told a timeout kills the command; execute instead promotes it to a background job.'
 },
 {
  'id':'BASH-NULL-EXIT-TEXT','severity':'major','classification':'residual','fleet45_overlap':'residual: first reported in fleet44/fleet45; sandbox_factories.rs remains byte-identical at the exact candidate',
  'surface':'foreground bash oracle text for null exitCode',
  'oracle_refs':['packages/shell/tool-bash/src/render.ts:53-60','packages/shell/tool-bash/src/index.ts:365-381','packages/shell/tool-bash/tests/tools.spec.ts:394'],
  'rust_refs':['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1133-1142'],
  'expected':'null exitCode interpolates literally as `[exit code: null]`; preparation timeout can production-reach exitCode null.',
  'actual':'The candidate checks as_i64() != Some(0), then renders unwrap_or_default(), so null becomes `[exit code: 0]` and falsely reports success for a process that never exited.',
  'reproduction':'Pure input {kind:"foreground", exitCode:null, signal:null, timedOut:true, stdout/stderr empty}: oracle emits `[timed out after Nms]\\n[exit code: null]`; candidate emits `[timed out after Nms]\\n[exit code: 0]`. See null-exit-oracle-diff.txt.'
 }
]
analysis={
 'candidate':'a70f8725f89a66a9ba425bb05e98adaf4003fe28',
 'fleet45_baseline':'94dca89161d346718661593dcac0d0b06be36273',
 'oracle':'4b399c39a6d1479cd84ca591b4d7c88e24d38a96',
 'method':'exact-candidate git show/read-only inspection; relevant fleet45/candidate blob comparison; mechanical oracle comparison; runtime probe artifacts separate when available',
 'byte_identity':{
  'sandbox_factories.rs':'identical',
  'inventory.rs':'identical',
  'bash-sandbox mod.rs':'identical',
  'bash-local process.rs':'identical',
  'subprocess execution.rs':'identical',
  'shell-env mod.rs':'identical',
  'runtime_boot.rs':'one test-only None argument added; production lines 447-450 unchanged',
 },
 'critical_negative_evidence':'git grep for workingDirectory|working_directory in sandbox_factories.rs returned no hits (workingdir-sandbox-grep.txt)',
 'matrix':matrix,
 'defect_ids':[d['id'] for d in defects],
 'classification_counts':{'residual':5,'new':0,'fixed':0,'stale':0},
}
(ART/'matrix.json').write_text(json.dumps(matrix,indent=2,ensure_ascii=False)+'\n')
(ART/'defects.json').write_text(json.dumps(defects,indent=2,ensure_ascii=False)+'\n')
(ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2,ensure_ascii=False)+'\n')
print('wrote static json')
