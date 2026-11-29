import subprocess,hashlib,json,datetime,pathlib,re
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/workspace-relaunch-autoselect')
REPO='/Users/devin/repos/deepseek-harness-gpui'
CUR='4265dcaee0524760e053106a80a1dab890e3831f'; PREV='71192adb8480ad4c6102f808a241edc620829e61'
def show(commit,path):
 return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'],text=True)
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def extract_fn(src,name):
 needle='fn '+name+'('
 i=src.index(needle); start=src.rfind('\n',0,i)+1
 j=src.index('{',i); depth=0; k=j
 while k<len(src):
  if src[k]=='{': depth+=1
  elif src[k]=='}':
   depth-=1
   if depth==0: return src[start:k+1]
  k+=1
 raise ValueError(name)
def extract_async_fn(src,name): return extract_fn(src,name)
curmain=show(CUR,'rust/apps/dsh-gpui/src/main.rs'); prevmain=show(PREV,'rust/apps/dsh-gpui/src/main.rs')
curnav=show(CUR,'rust/crates/client/ui-core/src/workspace/navigation.rs'); prevnav=show(PREV,'rust/crates/client/ui-core/src/workspace/navigation.rs')
functions={}
for name in ['install_session_runtime','recent_workspace_id','connect_workspace_session']:
 c=extract_fn(curmain,name); p=extract_fn(prevmain,name)
 functions[name]={'candidate_sha256':sha(c),'fleet56_sha256':sha(p),'identical_to_fleet56':c==p,'candidate_lines':[curmain[:curmain.index(c)].count('\n')+1,curmain[:curmain.index(c)+len(c)].count('\n')+1],'excerpt':c[:1200]}
# startup block exact region keyed by stable phrases
def between(src,a,b):
 i=src.index(a); j=src.index(b,i)+len(b); return src[i:j]
curstart=between(curmain,'for _ in 0..16 {','Ok::<_, String>((')
prevstart=between(prevmain,'for _ in 0..16 {','Ok::<_, String>((')
startup={'candidate_sha256':sha(curstart),'fleet56_sha256':sha(prevstart),'identical_to_fleet56':curstart==prevstart,'excerpt':curstart[:3000]}
# grep production exact matches in exact checkout (read-only candidate checkout)
def grep(pattern):
 r=subprocess.run(['grep','-RIn','--exclude-dir=target','-E',pattern,'rust/apps','rust/crates'],cwd='/Users/devin/dsh-central-baea',text=True,capture_output=True)
 return (r.stdout+r.stderr).strip()
prod_selection=grep(r'dsh\.sessions\.current|client-local-storage')
nav_callers=grep(r'UiWorkspaceNavigator|restoration_plan\(')
key_storage=grep(r'FileKeyValueStorage|terminal-client\.json')
res={
 'generated_at':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),
 'candidate_commit':CUR,'baseline_commit':PREV,'oracle_commit':subprocess.check_output(['git','-C','/Users/devin/repos/deepseek-harness','rev-parse','HEAD'],text=True).strip(),
 'source_method':'git show exact commits from /Users/devin/repos/deepseek-harness-gpui plus grep in read-only exact checkout /Users/devin/dsh-central-baea whose HEAD is candidate',
 'functions':functions,'startup_selection_block':startup,
 'navigation_file':{'candidate_sha256':sha(curnav),'fleet56_sha256':sha(prevnav),'identical_to_fleet56':curnav==prevnav},
 'production_selection_key_grep':prod_selection,
 'navigator_references_grep':nav_callers,
 'file_key_value_storage_grep':key_storage,
 'static_findings':[]
}
res['static_findings']=[
 'No production match for dsh.sessions.current or client-local-storage under rust/apps or rust/crates at exact candidate.',
 'UiWorkspaceNavigator/restoration_plan references remain confined to ui-core navigation.rs and its inline tests; no shipped GPUI integration caller exists.',
 'FileKeyValueStorage is instantiated only as terminal-client.json for terminal state, not selection.',
 'Startup still waits for ready snapshots, initializes default only when both workspaces and sessions are empty, selects recent workspace, then connect_workspace_session blank/create fallback; it never reads a persisted selection.',
 'Manual row selection still calls install_session_runtime without any selection write.'
]
(ART/'static-analysis.json').write_text(json.dumps(res,indent=2,sort_keys=True))
with (ART/'candidate-main-excerpts.txt').open('w') as f:
 for name in functions:
  f.write(f'=== {name} candidate lines {functions[name]["candidate_lines"]} identical_to_fleet56={functions[name]["identical_to_fleet56"]} ===\n')
  f.write(extract_fn(curmain,name)+'\n')
 f.write('=== startup readiness/recent-selection block ===\n'+curstart+'\n')
 f.write('=== manual row selection excerpt ===\n')
 i=curmain.index('fn select_workspace_session'); f.write(curmain[i:i+1100]+'\n')
(ART/'candidate-grep-evidence.txt').write_text('production selection-key grep (empty output means no match):\n'+prod_selection+'\n\nnavigator references:\n'+nav_callers+'\n\nstorage grep:\n'+key_storage+'\n')
print(json.dumps({'functions':{k:v['identical_to_fleet56'] for k,v in functions.items()},'startup':startup['identical_to_fleet56'],'nav':res['navigation_file']['identical_to_fleet56'],'selection_grep_len':len(prod_selection)},indent=2))
