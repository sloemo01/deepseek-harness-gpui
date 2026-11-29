#!/usr/bin/env python3
import hashlib, json, os, subprocess, datetime
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
OUT='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/workspace-ownership-race'
COMMIT='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
F45='94dca89161d346718661593dcac0d0b06be36273'
F48='95f4830e7a686e3877023d3e25579d64674e42f2'
F50='2af33fae601a4cfcadca2582fa313f4737286564'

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
    for j in range(brace,len(src)):
        if src[j]=='{': depth+=1
        elif src[j]=='}':
            depth-=1
            if depth==0: return src[i:j+1]
    raise ValueError('unclosed '+pat)

def sha(s): return hashlib.sha256(s.encode()).hexdigest()

candidate_ranges={
'rust/apps/web/src/backend.rs':[(2210,2223),(2504,2570),(2640,2735),(2889,2965),(3716,3810),(3823,4090),(5093,5128)],
'rust/crates/api/session-controller/src/units/u002/composition.rs':[(233,294)],
'rust/crates/api/session-controller/src/units/u002/commands.rs':[(281,338),(396,418),(858,866)],
'rust/crates/api/session-controller/src/units/u002/agent.rs':[(321,338),(497,630),(750,768)],
'rust/crates/api/session-controller/src/units/u002/live.rs':[(852,900),(1093,1165)],
'rust/crates/session/session-persistence/src/runtime.rs':[(180,260),(428,491),(493,542),(590,626),(657,770)],
'rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs':[(930,1066),(1098,1164),(1267,1289),(2917,3084)],
'rust/crates/session/session-projection/src/integration.rs':[(164,190),(252,275),(318,340)],
'rust/crates/session/session-projection/src/units/u038a/mod.rs':[(1183,1205),(1294,1341)],
'rust/crates/api/session-controller/src/units/u003/host.rs':[(33,57),(505,591)],
}
oracle_range_map={
'packages/api/session-controller/src/agent.ts':[(180,233),(321,420)],
'packages/api/session-controller/src/commands.ts':[(120,158),(202,218)],
'packages/core/agent/src/index.ts':[(182,195)],
'packages/session/session-persistence-jsonl/src/index.ts':[(514,557)],
'packages/session/session-persistence-jsonl/src/lease.ts':[(90,134)],
}
os.makedirs(OUT,exist_ok=True)
with open(os.path.join(OUT,'candidate-excerpts.txt'),'w') as out:
    out.write(f'Exact source read through git show {COMMIT}:<path>; parent checkout branch was not used.\n')
    for p,r in candidate_ranges.items(): write_ranges(p,r,out)
with open(os.path.join(OUT,'oracle-excerpts.txt'),'w') as out:
    head=subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD']).decode().strip()
    out.write(f'TypeScript oracle checkout HEAD {head}; files read read-only.\n')
    for p,r in oracle_range_map.items(): oracle_ranges(p,r,out)

function_checks=[
('rust/apps/web/src/backend.rs','async fn resolve_session_create','backend resolve_session_create'),
('rust/apps/web/src/backend.rs','async fn session_create(','backend session_create'),
('rust/apps/web/src/backend.rs','async fn session_rename(','backend session_rename'),
('rust/apps/web/src/backend.rs','async fn append_events(','backend append_events'),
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
    for label,commit in [('fleet45',F45),('fleet48',F48),('fleet50',F50),('candidate',COMMIT)]:
        try:
            src=git_show(commit,path); block=extract_fn(src,pat)
            vals[label]={'sha256':sha(block),'lines':len(block.splitlines()),'start_line':src[:src.index(pat)].count('\n')+1,'block':block}
        except Exception as e:
            vals[label]={'error':str(e)}
    comparisons[name]={
      'path':path,
      'fleet45':{k:v for k,v in vals['fleet45'].items() if k!='block'},
      'fleet48':{k:v for k,v in vals['fleet48'].items() if k!='block'},
      'fleet50':{k:v for k,v in vals['fleet50'].items() if k!='block'},
      'candidate':{k:v for k,v in vals['candidate'].items() if k!='block'},
      'candidate_byte_identical_to_fleet45': vals['fleet45'].get('block')==vals['candidate'].get('block'),
      'candidate_byte_identical_to_fleet48': vals['fleet48'].get('block')==vals['candidate'].get('block'),
      'candidate_byte_identical_to_fleet50': vals['fleet50'].get('block')==vals['candidate'].get('block'),
    }
file_comparison={}
for path in sorted(candidate_ranges):
    vals={}
    for label,commit in [('fleet45',F45),('candidate',COMMIT)]:
      data=subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'])
      vals[label+'_sha256']=hashlib.sha256(data).hexdigest()
    vals['byte_identical']=vals['fleet45_sha256']==vals['candidate_sha256']
    file_comparison[path]=vals
analysis={
 'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),
 'candidate_commit':COMMIT,
 'fleet45_baseline_commit':F45,
 'fleet48_stale_reference_commit':F48,
 'fleet50_stale_reference_commit':F50,
 'oracle_head':subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD']).decode().strip(),
 'source_method':'git show exact candidate; no mutable parent checkout source used',
 'file_comparison':file_comparison,
 'targeted_block_comparison':comparisons,
 'static_findings':[
  {'id':'WOR-CAND-001','status':'residual','evidence':'Unary session/create remains registered directly to BrowserBackend::session_create at backend.rs:5093-5102. The implementation uses runtime.create_session/flush_session at backend.rs:4021-4029, not composition.agents/SessionCommandController. The correct command plane is assembled at backend.rs:2510-2518, installed at 2563, composed at composition.rs:236-292, and u002/commands.rs:281-337 delegates create to agents.create_session.'},
  {'id':'WOR-CAND-002','status':'residual-implementation-changed','evidence':'Unary session/rename remains registered directly at backend.rs:5119-5128 and implemented through direct append_events at backend.rs:4060-4088. append_events cold-resumes directly and maps any resume failure to session/unavailable at backend.rs:2899-2906. The oracle-equivalent command rename resolves an owning Agent first at u002/commands.rs:396-418/862-866; AlreadyOwned maps to session/writer-held with sessionId at u002/agent.rs:758-762.'},
  {'id':'WOR-CAND-003','status':'residual','evidence':'create/resume registration failure calls detach_without_close at runtime.rs:538/582/623; detach_without_close at 482-490 unobserves/removes state but does not close the write handle. activate_session failure removes host/projection state at live.rs:869-898 without completing persistence writer close/lease rollback. Direct create explicit flush failure at backend.rs:4026-4029 propagates after runtime.create_session publication without rollback close.'},
  {'id':'WOR-CAND-004','status':'residual-latent','evidence':'u002 claim calls host.resume_agent at agent.rs:584-594 and only then checks host.is_blank at 597-603; live resume activates/publishes before returning at live.rs:1093-1139 via activate_session at 852-900. Production direct resolve_session_create resumes at backend.rs:3883-3884 and mints at 3891/3903 on a post-acquisition turn/start rereads without closing the writer. Oracle blankness is rechecked in pre-publication reuseSetup at oracle agent.ts:404-412.'},
  {'id':'WOR-CAND-005','status':'residual','evidence':'Backend cold projection tokens allocate from backend.rs:2644-2657 starting at one; live attachment tokens allocate independently from integration.rs:170/181/260-264 also starting at one. u038a/mod.rs:1184-1199 keys projection cells by session.token().to_string() constructed at 1294-1304, so equal numeric tokens from distinct cold/live sessions alias one watermark cell. Oracle cells are WeakMap-keyed by Session object identity at oracle session-projection/index.ts:238-253 and 838-854.'},
  {'id':'KERNEL-LEASE','status':'pass-static','evidence':'u020b/mod.rs:1105-1164 classifies nonblocking flock contention as AlreadyOwned, verifies inode/dev at acquisition, and Drop unlocks/closes the descriptor; because kernel flock is process/fd-owned, process death permits relaunch. Later appends intentionally do not reverify, matching oracle lease.ts:90-134.'},
 ],
}
with open(os.path.join(OUT,'static-analysis.json'),'w') as f: json.dump(analysis,f,indent=2)
print(json.dumps({'wrote':['candidate-excerpts.txt','oracle-excerpts.txt','static-analysis.json'],'analysis_findings':len(analysis['static_findings'])},indent=2))
