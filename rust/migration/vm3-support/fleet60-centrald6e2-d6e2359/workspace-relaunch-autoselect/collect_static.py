#!/usr/bin/env python3
import subprocess, hashlib, json, pathlib, datetime, re
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/workspace-relaunch-autoselect')
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
CAND='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
BASE='725e33f29b3c3e336fa9aade145c7de68d95701b'
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def run(args,cwd=None):
    p=subprocess.run(args,cwd=cwd,text=True,capture_output=True)
    return p
def gitshow(commit,path):
    p=run(['git','-C',REPO,'show',f'{commit}:{path}'])
    if p.returncode: raise RuntimeError(p.stderr)
    return p.stdout
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def lines_with_numbers(text,start,end):
    lines=text.splitlines()
    return '\n'.join(f'{i+1:6d}\t{lines[i]}' for i in range(start-1,min(end,len(lines))))
def find_line(text,needle):
    for i,l in enumerate(text.splitlines(),1):
        if needle in l: return i
    return None
def extract_function(text,signature):
    start=text.index(signature)
    # Rust functions in this file are indented four spaces; end at first line with exactly four spaces + } after start
    lines=text[start:].splitlines(True)
    out=[]
    for n,line in enumerate(lines):
        out.append(line)
        if n>0 and line=='    }\n': break
    return ''.join(out)
def extract_startup(text):
    start=text.index('                                        for _ in 0..16 {')
    end=text.index('                                    .await;',start)
    return text[start:end+len('                                    .await;')]+'\n'
def extract_connect(text): return extract_function(text,'async fn connect_workspace_session(')
def extract_forced(text):
    needle='        runtime.active_session_blank = if workspace_hint.is_some() {'
    start=text.index(needle)
    end=text.index('        };',start)+len('        };')+1
    return text[start:end]
def scan_pattern(pattern):
    p=run(['git','-C',REPO,'grep','-n','-E',pattern,CAND,'--','rust/apps','rust/crates'])
    return p.stdout.strip() if p.returncode==0 else '(no matches)'
def scan_files(pattern):
    p=run(['git','-C',REPO,'grep','-l','-E',pattern,CAND,'--','rust/apps','rust/crates'])
    return [x.split(':',1)[1] for x in p.stdout.strip().splitlines()] if p.returncode==0 else []
def blobsha(commit,path): return sha(gitshow(commit,path))
paths=['rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-core/src/workspace/navigation.rs','rust/apps/dsh-gpui/src/terminal.rs']
main=gitshow(CAND,paths[0]); oldmain=gitshow(BASE,paths[0])
nav=gitshow(CAND,paths[1]); term=gitshow(CAND,paths[2])
regions={}
for name,func in [
 ('select_workspace_session',lambda t:extract_function(t,'    fn select_workspace_session')),
 ('active_session_blank_forced_blank',extract_forced),
 ('startup_readiness_default_recent_create_block',extract_startup),
 ('connect_workspace_session',extract_connect)]:
    new=func(main); old=func(oldmain)
    regions[name]={'candidate_sha256':sha(new),'baseline_sha256':sha(old),'identical':new==old,'excerpt':new}
# commit evidence
lane_log=run(['git','-C',REPO,'log','--format=%h %s','--reverse',f'{BASE}..{CAND}','--']+paths).stdout.strip().splitlines()
all_log=run(['git','-C',REPO,'log','--format=%h %s','--reverse',f'{BASE}..{CAND}']).stdout.strip().splitlines()
# line refs
refs={
 'forced_blank':'rust/apps/dsh-gpui/src/main.rs:%d-%d'%(find_line(main,'runtime.active_session_blank = if workspace_hint.is_some()'),find_line(main,'runtime.active_session_blank = if workspace_hint.is_some()')+8),
 'manual_row_select_no_write':'rust/apps/dsh-gpui/src/main.rs:%d-%d'%(find_line(main,'fn select_workspace_session'),find_line(main,'fn select_workspace_session')+22),
 'terminal_only_storage':'rust/apps/dsh-gpui/src/main.rs:%d-%d'%(find_line(main,'let terminal_storage = terminal::FileKeyValueStorage::new'),find_line(main,'let terminal_storage = terminal::FileKeyValueStorage::new')+3),
 'startup_block':'rust/apps/dsh-gpui/src/main.rs:%d-%d'%(find_line(main,'for _ in 0..16 {'),find_line(main,'tokio::runtime::Handle::current()')+3),
 'connect_workspace_session':'rust/apps/dsh-gpui/src/main.rs:%d-%d'%(find_line(main,'async fn connect_workspace_session'),find_line(main,'async fn connect_workspace_session')+52),
}
# oracle facts and excerpts
oracle_head=run(['git','-C',ORACLE,'rev-parse','HEAD']).stdout.strip()
def oracle_file(path): return pathlib.Path(ORACLE,path).read_text()
onav=oracle_file('packages/client/ui-workspace/src/client/navigation.ts')
ostore=oracle_file('packages/client/store/src/index.ts')
oconv=oracle_file('packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx')
# fixed prior ranges after validating key lines still there
oracle_excerpts=[]
for title,path,text,ranges in [
 ('oracle navigation','packages/client/ui-workspace/src/client/navigation.ts',onav,[(168,180),(440,461),(474,512),(533,554)]),
 ('oracle store','packages/client/store/src/index.ts',ostore,[(146,162)]),
 ('oracle conversation','packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx',oconv,[(203,224)])]:
    oracle_excerpts.append(f'=== {title} {path} oracle {oracle_head} ===')
    for a,b in ranges: oracle_excerpts.append(lines_with_numbers(text,a,b)); oracle_excerpts.append('')
(ART/'oracle-excerpts.txt').write_text('\n'.join(oracle_excerpts))
# candidate excerpts exact with line refs
ce=[]
for label,key in [('forced blank','active_session_blank_forced_blank'),('manual row selection','select_workspace_session'),('connect workspace session','connect_workspace_session'),('startup readiness/default/recent/create','startup_readiness_default_recent_create_block')]:
    ce.append(f'=== {label} at {CAND} ===\n'+regions[key]['excerpt'])
(ART/'candidate-main-excerpts.txt').write_text('\n\n'.join(ce))
(ART/'candidate-navigation-excerpt.txt').write_text('\n'.join(lines_with_numbers(nav,1,90)+'\n\n'+lines_with_numbers(nav,320,375) for _ in [0]))
# grep evidence
grep=[]
grep.append(f'=== production scan for dsh.sessions.current / client-local-storage in rust/apps rust/crates at {CAND} ===\n'+scan_pattern(r'dsh\.sessions\.current|client-local-storage'))
grep.append(f'\n=== files containing restoration_plan/MainSelection in rust/crates rust/apps ===\n'+'\n'.join(scan_files(r'restoration_plan|MainSelection')))
grep.append(f'\n=== FileKeyValueStorage instantiations in rust/apps/dsh-gpui ===\n'+scan_pattern(r'FileKeyValueStorage::new'))
grep.append('\n=== whole-file identity fleet58candidate..fleet60candidate ===')
for p in paths:
    a=blobsha(BASE,p); b=blobsha(CAND,p); grep.append(f'{p} fleet58={a} fleet60={b} identical={"yes" if a==b else "no"}')
grep.append('\n=== region identity fleet58candidate..fleet60candidate ===')
for k,v in regions.items(): grep.append(f'{k} fleet58={v["baseline_sha256"]} fleet60={v["candidate_sha256"]} identical={"yes" if v["identical"] else "no"}')
grep.append('\n=== commits in fleet58candidate..fleet60candidate touching lane-relevant files ===\n'+('\n'.join(lane_log) if lane_log else '(none)'))
grep.append(f'\n=== all commits in range ({len(all_log)}) ===\n'+'\n'.join(all_log))
(ART/'candidate-grep-evidence.txt').write_text('\n'.join(grep)+'\n')
static={
 'generated_at':utc(),'candidate_commit':CAND,'baseline_commit':BASE,'oracle':{'checkout':oracle_head,'persist':'packages/client/ui-workspace/src/client/navigation.ts:175-176','watcher_retry':'navigation.ts:440-461','restoreSelection':'navigation.ts:474-503','replaceMain':'navigation.ts:533-554'},
 'file_identity_fleet58_to_fleet60':{p:{'fleet58':blobsha(BASE,p),'fleet60':blobsha(CAND,p),'identical':blobsha(BASE,p)==blobsha(CAND,p)} for p in paths},
 'region_identity_fleet58_to_fleet60':{k:{'identical':v['identical'],'fleet58':v['baseline_sha256'],'fleet60':v['candidate_sha256']} for k,v in regions.items()},
 'commits_touching_lane_files_in_range':lane_log,
 'line_references':refs,
 'production_scan':{
  'dsh_sessions_current_in_rust_apps_crates':'no matches' if scan_pattern(r'dsh\.sessions\.current')=='(no matches)' else 'matches present',
  'client_local_storage_in_rust_apps_crates':'no matches' if scan_pattern(r'client-local-storage')=='(no matches)' else 'matches present',
  'file_key_value_storage_instantiations':scan_pattern(r'FileKeyValueStorage::new'),
  'restoration_plan_MainSelection_files':scan_files(r'restoration_plan|MainSelection')},
 'range_commit_count':len(all_log),
 'range_commit_subjects':all_log,
}
# strip excerpts before json
(ART/'static-analysis.json').write_text(json.dumps(static,indent=2,sort_keys=True))
print(json.dumps({'ok':True,'artifact':str(ART),'regions':static['region_identity_fleet58_to_fleet60']},indent=2))
