#!/usr/bin/env python3
"""Exact-candidate static extraction for fleet60 bash-foreground-env-cwd.
Read-only for both repositories; writes only small line-numbered excerpts and JSON
into this lane's artifact directory."""
import hashlib, json, os, subprocess
from datetime import datetime, timezone
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/bash-foreground-env-cwd')
RUST=Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=Path('/Users/devin/repos/deepseek-harness')
CANDIDATE='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
FLEET45='94dca89161d346718661593dcac0d0b06be36273'
PRIOR_CANDIDATE='725e33f29b3c3e336fa9aade145c7de68d95701b'
FLEET54='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
FLEET44='2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git_show(commit,path):
    return subprocess.check_output(['git','-C',str(RUST),'show',f'{commit}:{path}'],text=True)
def git_rev(commit,path):
    p=subprocess.run(['git','-C',str(RUST),'rev-parse',f'{commit}:{path}'],text=True,capture_output=True)
    return p.stdout.strip() if p.returncode==0 else 'absent'
def oracle_rev():
    return subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'],text=True).strip()
def numbered(text,start,end):
    lines=text.splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(start,min(end,len(lines))+1))
def write_excerpt(base, name, text, ranges):
    out=[]
    for start,end,label in ranges:
        out.append(f'--- {label} lines {start}-{end} ---\n')
        out.append(numbered(text,start,end))
        out.append('\n')
    (ART/base/name).write_text(''.join(out))

def extract_rust(path,name,ranges):
    write_excerpt('source-rust-d6e2359',name,git_show(CANDIDATE,path),ranges)

def extract_oracle(path,name,ranges):
    text=(ORACLE/path).read_text()
    write_excerpt('source-oracle',name,text,ranges)

def main():
    started=utc()
    rust_dir=ART/'source-rust-d6e2359'; oracle_dir=ART/'source-oracle'
    rust_dir.mkdir(parents=True,exist_ok=True); oracle_dir.mkdir(parents=True,exist_ok=True)
    extract_rust('rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs','sandbox_factories.txt',[
        (675,724,'native factory registration: required services omit workingDirectory'),
        (774,905,'model-facing description, timeout/run_in_background schema, output schema'),
        (934,976,'bash normalization hard-codes stream spill fields to None'),
        (1015,1080,'stream value and renderer truncation spill fallback'),
        (1082,1194,'foreground renderer and null exitCode handling'),
        (1363,1376,'workdir resolution joins only the immutable fallback and performs no ensure'),
        (1378,1458,'timeout-promotion config and job output hard-codes spill_path None'),
        (1755,1790,'job-backed preparation timeout returns null exitCode in production shape'),
        (1984,1998,'session cwd selection and ExecutionFacts integration'),
        (1999,2115,'foreground execution/promotion dispatch'),
        (2160,2308,'job-aware schema construction and single registration capture'),
    ])
    extract_rust('rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs','bash_sandbox.txt',[
        (650,681,'executor result stream types have no spill field'),
        (1290,1305,'final collection emits only text/truncated'),
    ])
    extract_rust('rust/crates/subprocess/subprocess/src/execution.rs','subprocess_execution.txt',[
        (60,65,'integrated OutputRead has no spillPath'),
        (73,106,'bounded in-memory tail mechanics'),
    ])
    extract_rust('rust/crates/shell/bash-local/src/units/u110b/process.rs','bash_local_process.txt',[
        (74,113,'separate bash-local collector implements spill but is not the production executor'),
        (123,136,'spawn spec includes max_spill_bytes'),
    ])
    extract_rust('rust/crates/shell/shell-env/src/units/u114a/mod.rs','shell_env.txt',[
        (136,153,'execution fact input shape'),
        (334,377,'collector supports home/shell/session/profile/install/node facts'),
    ])
    extract_rust('rust/crates/boot/app-boot/src/units/u093b/profile_context.rs','profile_context.txt',[
        (21,42,'launcher-owned profile facts exist'),
    ])
    extract_rust('rust/apps/dsh/src/runtime_boot.rs','runtime_boot.txt',[
        (436,475,'launcher eval scope supplies profileContext name/dir'),
        (500,535,'plugin-manager profile facts provider includes install anchor'),
    ])
    extract_rust('rust/crates/core/agent/src/live.rs','agent_live.txt',[
        (466,471,'agent header is an immutable snapshot'),
    ])
    extract_rust('rust/crates/boot/app-boot/src/units/u093a/inventory.rs','inventory.txt',[
        (714,721,'working-directory remains a legacy admission'),
    ])
    extract_rust('rust/crates/boot/app-boot/src/units/u093a/mod.rs','base_profile_bash_rows.txt',[
        (356,383,'native production composition rows mount bash-sandbox then tool-bash'),
    ])
    extract_rust('rust/crates/bundle/base/oracle/cordis.patch.yml','base_patch_rows.txt',[
        (167,172,'base patch mounts working-directory'),
        (249,289,'base patch mounts sandbox policy/bash-sandbox/shell-env/tool-bash'),
    ])
    extract_oracle(Path('packages/shell/tool-bash/src/index.ts'),'tool_bash_index.txt',[
        (14,36,'oracle tool injection includes workingDirectory'),
        (176,210,'oracle resolveWorkdir and canonical spill-carrying result'),
        (247,305,'oracle background/promotion composition inputs'),
        (365,381,'preparation timeout is production-reachable null exitCode'),
        (414,435,'oracle timeout/run_in_background schema text follows composition'),
        (449,520,'oracle output schema uses integer exitCode and spillPath'),
        (524,576,'oracle execute awaits workingDirectory.ensure and collects complete shellEnv'),
        (583,601,'oracle dynamically registers foreground-only/job-backed schemas'),
    ])
    extract_oracle(Path('packages/shell/tool-bash/src/render.ts'),'tool_bash_render.txt',[
        (11,15,'oracle truncation spill renderer'),
        (52,61,'oracle null/nonzero exitCode renderer'),
    ])
    extract_oracle(Path('packages/session/working-directory/src/index.ts'),'working_directory.txt',[
        (148,189,'oracle projection-backed get and validating/recovering ensure'),
    ])
    extract_oracle(Path('packages/shell/shell-env/src/index.ts'),'shell_env.txt',[
        (159,200,'oracle managed environment builtins and contributors'),
    ])
    extract_oracle(Path('packages/shell/bash-local/src/index.ts'),'bash_local.txt',[
        (37,63,'oracle spill cap and finalOutput'),
        (100,106,'oracle maxSpillBytes config'),
        (157,166,'oracle collect modes request spill for both streams'),
        (370,382,'oracle foreground result carries finalOutput'),
    ])
    extract_oracle(Path('packages/subprocess/subprocess/src/types.ts'),'subprocess_types.txt',[
        (21,29,'oracle CollectedOutput spillPath contract'),
        (38,52,'oracle collect spill request contract'),
        (123,132,'oracle OutputRead spillPath contract'),
    ])
    relevant=[
      'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs',
      'rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs',
      'rust/crates/subprocess/subprocess/src/execution.rs',
      'rust/crates/shell/bash-local/src/units/u110b/process.rs',
      'rust/crates/shell/shell-env/src/units/u114a/mod.rs',
      'rust/crates/core/agent/src/live.rs',
      'rust/crates/boot/app-boot/src/units/u093a/inventory.rs',
      'rust/crates/boot/app-boot/src/units/u093b/profile_context.rs',
      'rust/apps/dsh/src/runtime_boot.rs',
      'rust/crates/boot/app-boot/src/units/u093a/mod.rs',
      'rust/crates/boot/app-boot/src/units/u093a/agent_plane_bridge.rs',
      'rust/crates/bundle/base/oracle/cordis.patch.yml',
      'rust/crates/api/terminal-controller/src/units/u004b/shells.rs',
    ]
    rows=[]
    for path in relevant:
        rows.append({'path':path,'fleet44_blob':git_rev(FLEET44,path),'fleet45_blob':git_rev(FLEET45,path),'priorfleet58_blob':git_rev(PRIOR_CANDIDATE,path),'candidate_blob':git_rev(CANDIDATE,path),'priorfleet58_candidate_same':git_rev(PRIOR_CANDIDATE,path)==git_rev(CANDIDATE,path)})
    diff=subprocess.run(['git','-C',str(RUST),'diff','--unified=20',PRIOR_CANDIDATE,CANDIDATE,'--','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs'],text=True,capture_output=True).stdout
    (ART/'static-diff-check.txt').write_text('# relevant blob continuity (fleet44/fleet45/priorfleet58/candidate)\n'+''.join(f"{r['path']}\n  fleet44={r['fleet44_blob']}\n  fleet45={r['fleet45_blob']}\n  priorfleet58={r['priorfleet58_blob']}\n  candidate={r['candidate_blob']}\n  priorfleet58_candidate_same={r['priorfleet58_candidate_same']}\n" for r in rows)+'\n# priorfleet58..candidate sandbox_factories.rs diff (complete output, context 20)\n'+diff)
    sandbox=git_show(CANDIDATE,'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs')
    analysis={
      'generated_at':utc(),'started_at':started,'candidate_commit':CANDIDATE,'fleet45_commit':FLEET45,'oracle_commit':oracle_rev(),
      'mechanical_facts':{
        'tool_bash_required_services':['tools','shell','systemPrompt','shellEnv','sandboxPolicy'],
        'workingDirectory_string_in_sandbox_factories':'workingDirectory' in sandbox or 'working_directory' in sandbox,
        'candidate_sets_profile_none':'profile: None' in sandbox,
        'candidate_sets_node_executable_none':'node_executable: None' in sandbox,
        'candidate_bash_stdout_spill_none':'stdout_spill: None' in sandbox,
        'candidate_bash_stderr_spill_none':'stderr_spill: None' in sandbox,
        'timeout_schema_contains_promotion_text':'moves to the background as a job instead of being killed' in sandbox,
        'timeout_schema_contains_kill_text':'kills the command on expiry' in sandbox,
        'bash_background_schema_conditional_removal':'properties.remove("run_in_background")' in sandbox,
        'null_exit_uses_unwrap_or_default':'.get("exitCode")\n                .and_then(Value::as_i64)\n                .unwrap_or_default()' in sandbox,
        'exitcode_schema_number':'"exitCode": { "oneOf": [{ "type": "number" }, { "type": "null" }] }' in sandbox,
        'priorfleet58_candidate_relevant_blob_rows':rows,
      }
    }
    (ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2)+'\n')
    # Focused pure-renderer contrast for the production-reachable null-exit shape.
    oracle='[timed out after 100ms]\n[exit code: null]'
    candidate='[timed out after 100ms]\n[exit code: 0]'
    (ART/'null-exit-oracle-diff.txt').write_text('input={kind:"foreground",exitCode:null,signal:null,timedOut:true,timeoutMs:100,stdout/stderr empty}\n--- oracle renderResult (packages/shell/tool-bash/src/render.ts:57-60) ---\n'+( '(no output)\n'+oracle)+'\n--- candidate render_shell_result (sandbox_factories.rs:1174-1183) ---\n'+( '(no output)\n'+candidate)+'\n')
    print(json.dumps({'ok':True,'generated_at':analysis['generated_at'],'oracle_commit':analysis['oracle_commit'],'facts':analysis['mechanical_facts']},indent=2))
if __name__=='__main__': main()
