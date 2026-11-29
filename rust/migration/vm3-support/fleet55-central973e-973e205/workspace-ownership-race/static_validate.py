#!/usr/bin/env python3
"""Exact-commit static validation for fleet55 workspace-ownership-race."""
import hashlib,json,subprocess,os
from pathlib import Path
from datetime import datetime,timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/workspace-ownership-race')
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
COMMIT='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
FLEET54='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
FLEET53='6839679c8d6163bd9a392e397c242a1b385b661f'
FLEET54_HASHES={
 'rust/apps/web/src/backend.rs':'6bc8cf5942dbdc944e6f3ea6b9cdae5236e04d3e75b3c19f82d1302c160bd0d9',
 'rust/crates/api/session-controller/src/units/u002/agent.rs':'ba48e65b334ff3f21f8ff6e2f42a6edc83d186131671049a3ac2e4e6c4e887c5',
 'rust/crates/api/session-controller/src/units/u002/commands.rs':'d2901a16417cd9bb83c6982b6a05fd1ad986d07034b638cfe42b6efdc3639a0a',
 'rust/crates/api/session-controller/src/units/u002/composition.rs':'ad57d6fbfe83169e89b40b209879fd5f930249c1268ab1fad707b0205c16397b',
 'rust/crates/api/session-controller/src/units/u002/live.rs':'6b172a56d661c8221db51a32bfb4ccc6edde811b5536c9bff6b6e809235ef6fb',
 'rust/crates/session/session-persistence/src/runtime.rs':'360e2d58913ddd84e8fd42efc18551e4a710e9116b8247a5ffa54df8261e0913',
 'rust/crates/session/session-projection/src/integration.rs':'a4187e3f44c93d0cb203b657d6c048050b512b9c74bc74b0ed3c2c15c172aeb4',
 'rust/crates/session/session-projection/src/units/u038a/mod.rs':'ade4ddb05a179c894a1c4d2f11721a04d468e128ed649776dce20c1a24f682ca',
}
def utc(): return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z')
def show(commit,path):
 return subprocess.check_output(['git','-C',RUST,'show',f'{commit}:{path}'],text=True)
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def lines_containing(lines,needle): return [i for i,l in enumerate(lines,1) if needle in l]
def excerpt(path,lines,ranges):
 out=[]
 for a,b in ranges:
  out.append(f'--- {path}:{a}-{b}')
  for n in range(a,min(b,len(lines))+1): out.append(f'{n}: {lines[n-1]}')
 return '\n'.join(out)
files=list(FLEET54_HASHES)
texts={p:show(COMMIT,p) for p in files}
line_map={p:texts[p].splitlines() for p in files}
# Oracle text from the clean exact checkout at HEAD 4b399c39.
oracle_paths=[
 'packages/api/session-controller/src/commands.ts',
 'packages/api/session-controller/src/agent.ts',
 'packages/core/agent/src/index.ts',
 'packages/session/session-persistence-jsonl/src/index.ts',
 'packages/session/session-persistence-jsonl/src/lease.ts',
 'packages/session/session-title/src/index.ts',
 'packages/session/session-title/tests/projection.spec.ts',
]
oracle={}
for p in oracle_paths:
 fp=Path(ORACLE)/p
 oracle[p]={'text':fp.read_text(),'sha256':hashlib.sha256(fp.read_bytes()).hexdigest()}
hashes={}
for p,t in texts.items():
 cur=sha(t)
 hashes[p]={
  'candidate_sha256':cur,
  'fleet54_sha256':FLEET54_HASHES[p],
  'unchanged_from_fleet54':cur==FLEET54_HASHES[p],
 }
 try:
  old=show(FLEET53,p)
  hashes[p]['fleet53_sha256']=sha(old)
  hashes[p]['unchanged_from_fleet53']=cur==sha(old)
 except Exception as e:
  hashes[p]['fleet53_error']=repr(e)
backend=line_map['rust/apps/web/src/backend.rs']
agent=line_map['rust/crates/api/session-controller/src/units/u002/agent.rs']
commands=line_map['rust/crates/api/session-controller/src/units/u002/commands.rs']
live=line_map['rust/crates/api/session-controller/src/units/u002/live.rs']
persist=line_map['rust/crates/session/session-persistence/src/runtime.rs']
integration=line_map['rust/crates/session/session-projection/src/integration.rs']
create_reg=[n for n in lines_containing(backend,'backend.session_create(request).await') if n < 6000]
rename_reg=[n for n in lines_containing(backend,'backend.session_rename(request).await') if n < 6000]
create_direct=[n for n in lines_containing(backend,'.create_session_with_seed(header.clone(), permission_seed, None, None)')+lines_containing(backend,'.create_session(header)') if 4392 <= n <= 4486]
flush_direct=[n for n in lines_containing(backend,'.flush_session(&session)') if 4392 <= n <= 4486]
append_resume_err=lines_containing(backend,'.map_err(|error| failure("session/unavailable", error.to_string()))?')
rename_append=lines_containing(backend,'.append_events(request.session_id.as_str(), vec![item])')
alloc_backend=lines_containing(backend,'self.projections.allocate_facade_token()')
alloc_integration=lines_containing(integration,'self.allocate_facade_token()')
compose_lines=lines_containing(backend,'NativeSessionComposition::compose_with_preset_binding')
install_lines=[n for n in lines_containing(backend,'backend.install_command_serving') if n < 6000]
cmd_create_delegate=lines_containing(commands,'.create_session(ApiSessionCreateRequest')
cmd_rename_resolve=lines_containing(commands,'let agent = self.resolve_agent(&request.session_id).await?')
agent_err_direct=lines_containing(agent,'Err(error) => Err(self.map_resume_error(session_id, error))')
agent_map_already=lines_containing(agent,'AgentServiceFailure::AlreadyOwned(message) => RemoteError::new')
resume_call=lines_containing(agent,'.resume_agent(AgentCompositionRequest')
blank_check=lines_containing(agent,'if !self.host.is_blank(&agent)')
detach_lines=lines_containing(persist,'self.detach_without_close(&attachment)')
# Determine whether map_resume_error body has a live-agent reread.
start=(agent_map_already[0] if agent_map_already else 751)-20
end=(agent_map_already[0] if agent_map_already else 751)+20
map_body='\n'.join(agent[start-1:end])
map_has_recheck='live_agent_result' in map_body
facts={
 'generated_at':utc(),
 'candidate_commit':COMMIT,
 'comparison_baseline_commit':FLEET54,
 'oracle':{'head':subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip(),'status_clean':subprocess.check_output(['git','-C',ORACLE,'status','--porcelain'],text=True).strip()==''},
 'file_hashes':hashes,
 'create_plane':{
  'registration_calls_backend_session_create_lines':create_reg,
  'direct_runtime_create_lines':create_direct,
  'direct_runtime_flush_lines':flush_direct,
  'assembled_composition_lines':compose_lines,
  'command_serving_installed_lines':install_lines,
  'command_controller_delegates_to_agents_create_session_lines':cmd_create_delegate,
  'oracle_mechanical_expectation':'packages/api/session-controller/src/commands.ts:120-158 create delegates to agents.createSession',
  'residual':bool(create_reg and create_direct and compose_lines and install_lines and cmd_create_delegate),
  'changed_note':'candidate direct create now uses create_session_with_seed for permission seeding, but remains handwritten persistence path rather than command controller',
 },
 'rename_plane':{
  'registration_calls_backend_session_rename_lines':rename_reg,
  'direct_append_events_lines':rename_append,
  'append_resume_error_mapped_session_unavailable_lines':append_resume_err,
  'command_controller_rename_resolves_agent_lines':cmd_rename_resolve,
  'oracle_expected_error':'session/writer-held with sessionId when a foreign writer holds the session',
  'residual':bool(rename_reg and rename_append and append_resume_err and cmd_rename_resolve),
 },
 'resume_error_recheck':{
  'error_path_direct_map_lines':agent_err_direct,
  'map_resume_error_alreadyowned_lines':agent_map_already,
  'map_resume_error_contains_live_agent_recheck':map_has_recheck,
  'oracle_lines':'packages/api/session-controller/src/agent.ts:194-201 re-reads liveAgent before writer-held',
  'residual':bool(agent_err_direct and agent_map_already and not map_has_recheck),
 },
 'blankness_ordering':{
  'host_resume_call_lines':resume_call,
  'post_activation_is_blank_lines':blank_check,
  'live_activate_before_return_lines':lines_containing(live,'activate')+lines_containing(live,'publish'),
  'oracle_prepublication_setup':'oracle reuseSetup checks blankness inside agent resume setup before publication at agent.ts:404-412',
  'residual':bool(resume_call and blank_check and min(blank_check)>min(resume_call)),
 },
 'rollback':{
  'detach_without_close_lines':detach_lines,
  'direct_create_flush_failure_no_cleanup_lines':flush_direct,
  'persist_runtime_unchanged_from_fleet54':hashes['rust/crates/session/session-persistence/src/runtime.rs']['unchanged_from_fleet54'],
  'persist_runtime_unchanged_from_fleet53':hashes['rust/crates/session/session-persistence/src/runtime.rs'].get('unchanged_from_fleet53'),
  'residual':bool(detach_lines and flush_direct),
 },
 'projection_identity':{
  'backend_uses_runtime_allocator_lines':alloc_backend,
  'integration_allocate_token_lines':alloc_integration,
  'oracle_title_init_null':'packages/session/session-title/src/index.ts:267-279 init null',
  'fixed_by_static_mechanism':bool(alloc_backend and alloc_integration),
 },
 'oracle_file_hashes':{p:v['sha256'] for p,v in oracle.items()},
}
# Small excerpts, no source file copies.
candidate_ranges={
 'rust/apps/web/src/backend.rs':[(2690,2784),(2941,2957),(3321,3338),(4392,4486),(4514,4546),(5706,5740)],
 'rust/crates/api/session-controller/src/units/u002/agent.rs':[(275,320),(580,604),(751,762)],
 'rust/crates/api/session-controller/src/units/u002/commands.rs':[(281,337),(396,414)],
 'rust/crates/api/session-controller/src/units/u002/live.rs':[(852,905),(1097,1120)],
 'rust/crates/session/session-persistence/src/runtime.rs':[(190,240),(482,490),(534,540),(619,624)],
 'rust/crates/session/session-projection/src/integration.rs':[(190,196),(260,270)],
}
with open(ART/'candidate-excerpts.txt','w') as f:
 for p,ranges in candidate_ranges.items():
  f.write(excerpt(p,line_map[p],ranges)+'\n\n')
oracle_ranges={
 'packages/api/session-controller/src/commands.ts':[(120,158),(202,210)],
 'packages/api/session-controller/src/agent.ts':[(181,233),(332,380),(404,412)],
 'packages/core/agent/src/index.ts':[(182,195)],
 'packages/session/session-persistence-jsonl/src/index.ts':[(514,557)],
 'packages/session/session-persistence-jsonl/src/lease.ts':[(118,134)],
 'packages/session/session-title/src/index.ts':[(267,279)],
 'packages/session/session-title/tests/projection.spec.ts':[(35,39)],
}
with open(ART/'oracle-excerpts.txt','w') as f:
 for p,ranges in oracle_ranges.items():
  lines=oracle[p]['text'].splitlines()
  f.write(excerpt(p,lines,ranges)+'\n\n')
with open(ART/'static-analysis.json','w') as f: json.dump(facts,f,indent=2,sort_keys=True)
print(json.dumps(facts,indent=2,sort_keys=True))
