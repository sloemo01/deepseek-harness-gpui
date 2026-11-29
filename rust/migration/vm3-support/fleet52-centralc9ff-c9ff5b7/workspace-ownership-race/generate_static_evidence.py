#!/usr/bin/env python3
"""Generate exact-candidate static ownership/write-handle evidence. Reads Rust source only through git show."""
import hashlib, json, os, subprocess, datetime
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
OUT='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/workspace-ownership-race'
COMMIT='c9ff5b7565c004d124b2c523119c712b01256938'
BASES={
 'fleet45':'94dca89161d346718661593dcac0d0b06be36273',
 'fleet48':'95f4830e7a686e3877023d3e25579d64674e42f2',
 'fleet50':'2af33fae601a4cfcadca2582fa313f4737286564',
 'fleet51':'43a8b500b647d1f89bd4100fd6a8a2da04bec9a0',
}

def git_show(commit,path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}']).decode()

def write_ranges(path, ranges, out):
    src=git_show(COMMIT,path).splitlines()
    for a,b in ranges:
        out.write(f'\n--- exact candidate {COMMIT} {path}:{a}-{b}\n')
        for i in range(a,min(b,len(src))+1):
            out.write(f'{i}: {src[i-1]}\n')

def oracle_ranges(path, ranges, out):
    full=os.path.join(ORACLE,path)
    src=open(full).read().splitlines()
    for a,b in ranges:
        out.write(f'\n--- TypeScript oracle {path}:{a}-{b}\n')
        for i in range(a,min(b,len(src))+1):
            out.write(f'{i}: {src[i-1]}\n')

def extract_fn(src, pat):
    i=src.index(pat); brace=src.index('{',i); depth=0
    in_str=False; esc=False; in_line=False; in_block=False; in_char=False
    # Rust/TS function bodies here do not depend on braces in strings for extraction;
    # a simple depth scan is enough for these exact units and matches prior fleets.
    for j in range(brace,len(src)):
        if src[j]=='{': depth+=1
        elif src[j]=='}':
            depth-=1
            if depth==0: return src[i:j+1]
    raise ValueError('unclosed '+pat)

def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def line_of(src,pat): return src[:src.index(pat)].count('\n')+1

candidate_ranges={
'rust/apps/web/src/backend.rs':[(1768,1809),(2558,2625),(2688,2735),(3078,3149),(4016,4251),(4253,4285),(5328,5363)],
'rust/crates/api/session-controller/src/units/u002/composition.rs':[(233,294)],
'rust/crates/api/session-controller/src/units/u002/commands.rs':[(281,338),(396,418),(858,866)],
'rust/crates/api/session-controller/src/units/u002/agent.rs':[(497,630),(750,768)],
'rust/crates/api/session-controller/src/units/u002/live.rs':[(852,900),(1093,1165)],
'rust/crates/session/session-persistence/src/runtime.rs':[(428,491),(493,542),(590,626)],
'rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs':[(1098,1164),(1267,1289)],
'rust/crates/session/session-projection/src/integration.rs':[(166,190),(251,275)],
'rust/crates/session/session-projection/src/units/u038a/mod.rs':[(1183,1205),(1278,1341)],
}
oracle_range_map={
'packages/api/session-controller/src/agent.ts':[(180,233),(321,420)],
'packages/api/session-controller/src/commands.ts':[(120,158),(202,218)],
'packages/core/agent/src/index.ts':[(182,205)],
'packages/session/session-persistence-jsonl/src/index.ts':[(514,557)],
'packages/session/session-persistence-jsonl/src/lease.ts':[(90,134)],
'packages/session/session-projection/src/index.ts':[(238,253),(838,854)],
}
os.makedirs(OUT,exist_ok=True)
with open(os.path.join(OUT,'candidate-excerpts.txt'),'w') as out:
    out.write(f'Exact source read through git show {COMMIT}:<path>; parent checkout branch was not used.\n')
    for p,r in candidate_ranges.items(): write_ranges(p,r,out)
oracle_head=subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD']).decode().strip()
with open(os.path.join(OUT,'oracle-excerpts.txt'),'w') as out:
    out.write(f'TypeScript oracle checkout HEAD {oracle_head}; files read read-only.\n')
    for p,r in oracle_range_map.items(): oracle_ranges(p,r,out)

function_checks=[
('rust/apps/web/src/backend.rs','async fn resolve_session_create','backend resolve_session_create'),
('rust/apps/web/src/backend.rs','async fn session_create(','backend session_create'),
('rust/apps/web/src/backend.rs','async fn session_rename(','backend session_rename'),
('rust/apps/web/src/backend.rs','async fn append_events(','backend append_events'),
('rust/apps/web/src/backend.rs','fn projection_token','backend projection_token'),
('rust/crates/api/session-controller/src/units/u002/agent.rs','async fn claim<F>','u002 agent claim'),
('rust/crates/api/session-controller/src/units/u002/live.rs','async fn activate_session','u002 live activate_session'),
('rust/crates/api/session-controller/src/units/u002/live.rs','async fn resume_agent','u002 live resume_agent'),
('rust/crates/session/session-persistence/src/runtime.rs','fn detach_without_close','runtime detach_without_close'),
('rust/crates/session/session-persistence/src/runtime.rs','pub async fn create_session_with_seed','runtime create_session_with_seed'),
('rust/crates/session/session-persistence/src/runtime.rs','pub async fn resume_session','runtime resume_session'),
]
comparisons={}
for path,pat,name in function_checks:
    vals={}
    for label,commit in list(BASES.items())+[('candidate',COMMIT)]:
        try:
            src=git_show(commit,path); block=extract_fn(src,pat)
            vals[label]={'sha256':sha(block),'lines':len(block.splitlines()),'start_line':line_of(src,pat),'block':block}
        except Exception as e:
            vals[label]={'error':str(e)}
    comparisons[name]={
      'path':path,
      **{label:{k:v for k,v in vals[label].items() if k!='block'} for label in list(BASES)+['candidate']},
      'candidate_byte_identical_to_fleet45': vals['fleet45'].get('block')==vals['candidate'].get('block'),
      'candidate_byte_identical_to_fleet48': vals['fleet48'].get('block')==vals['candidate'].get('block'),
      'candidate_byte_identical_to_fleet50': vals['fleet50'].get('block')==vals['candidate'].get('block'),
      'candidate_byte_identical_to_fleet51': vals['fleet51'].get('block')==vals['candidate'].get('block'),
    }
file_comparison={}
for path in sorted(candidate_ranges):
    vals={}
    for label,commit in list(BASES.items())+[('candidate',COMMIT)]:
      data=subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'])
      vals[label+'_sha256']=hashlib.sha256(data).hexdigest()
    vals['candidate_byte_identical_to_fleet45']=vals['fleet45_sha256']==vals['candidate_sha256']
    vals['candidate_byte_identical_to_fleet51']=vals['fleet51_sha256']==vals['candidate_sha256']
    file_comparison[path]=vals

# Exact line references, computed from the candidate source rather than copied.
csrc=git_show(COMMIT,'rust/apps/web/src/backend.rs')
line_refs={
 'composition_compose':line_of(csrc,'NativeSessionComposition::compose'),
 'command_serving_install':line_of(csrc,'backend.install_command_serving'),
 'projection_token_fn':line_of(csrc,'fn projection_token'),
 'next_projection_token_init':line_of(csrc,'next_projection_token: AtomicU64::new(1)'),
 'append_events_fn':line_of(csrc,'async fn append_events'),
 'resolve_create_fn':line_of(csrc,'async fn resolve_session_create'),
 'create_fn':line_of(csrc,'async fn session_create('),
 'create_writer':line_of(csrc,'.create_session(header.clone())'),
 'create_flush':line_of(csrc,'self.runtime\n                .flush_session(&session)') + 1,
 'rename_fn':line_of(csrc,'async fn session_rename('),
 'register_create':line_of(csrc,'register_unary(&mut dispatcher, "session", "create"'),
 'register_rename':line_of(csrc,'register_unary(&mut dispatcher, "session", "rename"'),
}
analysis={
 'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),
 'candidate_commit':COMMIT,
 'baseline_commits':BASES,
 'oracle_head':oracle_head,
 'source_method':'git show exact candidate; no mutable parent checkout source used',
 'line_refs':line_refs,
 'file_comparison':file_comparison,
 'targeted_block_comparison':comparisons,
 'static_findings':[
  {'id':'WOR-CAND-001','status':'residual','evidence':'Unary session/create remains registered directly to BrowserBackend::session_create at backend.rs:5328-5337. The implementation uses runtime.create_session/flush_session at backend.rs:4214-4222, not composition.agents/SessionCommandController. The correct command plane is assembled at backend.rs:2563-2572, installed at 2619, composed at composition.rs:236-292, and u002/commands.rs:281-337 delegates create to agents.create_session.'},
  {'id':'WOR-CAND-002','status':'residual','evidence':'Unary session/rename remains registered directly at backend.rs:5354-5363 and implemented through direct append_events at backend.rs:4253-4285. append_events cold-resumes directly and maps any resume failure to session/unavailable at backend.rs:3095-3099. The oracle-equivalent command rename resolves an owning Agent first at u002/commands.rs:396-418; AlreadyOwned maps to session/writer-held with sessionId at u002/agent.rs:758-762.'},
  {'id':'WOR-CAND-003','status':'residual','evidence':'create/resume registration failure calls detach_without_close at runtime.rs:538/582/623; detach_without_close at 482-490 unobserves/removes state but does not close the write handle. activate_session failure removes host/projection state at live.rs:869-898 without completing persistence writer close/lease rollback. Direct create explicit flush failure at backend.rs:4219-4222 propagates after runtime.create_session publication without rollback close.'},
  {'id':'WOR-CAND-004','status':'residual','evidence':'u002 claim calls host.resume_agent at agent.rs:584-594 and only then checks host.is_blank at 597-603; live resume activates/publishes before returning at live.rs:1093-1139 via activate_session at 852-900. Production direct resolve_session_create resumes at backend.rs:4076-4078 and mints at 4084/4089/4096 on post-acquisition turn/start rereads without closing the writer. Oracle blankness is rechecked in pre-publication reuseSetup at oracle agent.ts:404-412.'},
  {'id':'WOR-CAND-005','status':'residual','evidence':'Backend cold projection tokens allocate from backend.rs:2596/2708-2719 starting at one; live attachment tokens allocate independently from integration.rs:170/181/260-264 also starting at one. u038a/mod.rs:1184-1199 keys projection cells by session.token().to_string() constructed at 1298-1304, so equal numeric tokens from distinct cold/live sessions alias one watermark cell. Oracle cells are WeakMap-keyed by Session object identity at oracle session-projection/index.ts:238-253 and 838-854.'},
  {'id':'KERNEL-LEASE','status':'pass-static','evidence':'u020b/mod.rs:1105-1164 classifies nonblocking flock contention as AlreadyOwned, verifies inode/dev at acquisition, and Drop unlocks/closes the descriptor; because kernel flock is process/fd-owned, process death permits relaunch. This closely matches oracle lease.ts:90-134.'},
 ],
}
with open(os.path.join(OUT,'static-analysis.json'),'w') as f: json.dump(analysis,f,indent=2)
print(json.dumps({'wrote':['candidate-excerpts.txt','oracle-excerpts.txt','static-analysis.json'],'analysis_findings':len(analysis['static_findings'])},indent=2))
