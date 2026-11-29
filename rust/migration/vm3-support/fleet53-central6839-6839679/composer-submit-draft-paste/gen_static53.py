import subprocess,pathlib,json,hashlib,datetime,os,re
COMMIT='6839679c8d6163bd9a392e397c242a1b385b661f'
PREV='c9ff5b7565c004d124b2c523119c712b01256938'
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/composer-submit-draft-paste')
EX=ART/'excerpts'; EX.mkdir(parents=True,exist_ok=True)
LOG=ART/'logs'; LOG.mkdir(parents=True,exist_ok=True)
def sh(cmd,cwd=None):
 return subprocess.run(cmd,cwd=cwd,text=True,capture_output=True,check=True).stdout
def gitshow(path):
 return sh(['git','show',f'{COMMIT}:{path}'],cwd=RUST)
def write_excerpt(name,content,start_end=None):
 lines=content.splitlines()
 if start_end:
  keep=[]
  for a,b in start_end:
   for n in range(a,min(b,len(lines))+1): keep.append((n,lines[n-1]))
  # preserve order, dedupe
  seen=set(); rows=[]
  for n,l in keep:
   if n not in seen: rows.append((n,l)); seen.add(n)
 else: rows=list(enumerate(lines,1))
 text='\n'.join(f'{n}\t{l}' for n,l in rows)+'\n'
 (EX/name).write_text(text)
 return text
candidate_files={
 'main':'rust/apps/dsh-gpui/src/main.rs',
 'input_bar':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
 'composer_view':'rust/crates/ui-prelude/src/composer_view.rs',
 'draft_state':'rust/crates/client/ui-core/src/composer/draft_state.rs',
 'input_facade':'rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs',
 'rich_runtime':'rust/crates/client/ui-conversation/src/units/u121b/runtime.rs',
 'stores':'rust/crates/client/ui-conversation/src/units/u125a/stores.rs',
 'session':'rust/crates/api/session-controller/src/units/u003/session.rs',
}
contents={k:gitshow(p) for k,p in candidate_files.items()}
hashes={p:hashlib.sha256(c.encode()).hexdigest() for p,c in zip(candidate_files.values(),contents.values())}
prevhash={}
for k,p in candidate_files.items():
 r=subprocess.run(['git','show',f'{PREV}:{p}'],cwd=RUST,text=True,capture_output=True)
 prevhash[p]=hashlib.sha256(r.stdout.encode()).hexdigest() if r.returncode==0 else None
write_excerpt('candidate-main-submit-routing.txt',contents['main'],[(5160,5225)])
write_excerpt('candidate-main-command-execute.txt',contents['main'],[(12269,12316),(12400,12412)])
write_excerpt('candidate-main-ordinary-admission.txt',contents['main'],[(13469,13477),(13530,13688)])
write_excerpt('candidate-main-session-drafts.txt',contents['main'],[(1872,1925),(10919,11067),(13713,13738)])
write_excerpt('candidate-main-input-facts.txt',contents['main'],[(18841,18865),(19010,19066)])
write_excerpt('candidate-input-bar.txt',contents['input_bar'],[(101,125),(152,247),(477,500),(542,633)])
write_excerpt('candidate-composer-view.txt',contents['composer_view'],[(15,45),(90,125),(155,214),(300,333)])
write_excerpt('candidate-draft-state.txt',contents['draft_state'],[(18,34),(161,178),(250,294)])
write_excerpt('candidate-session-command.txt',contents['session'],[(648,675)])
write_excerpt('candidate-rich-runtime-sanitizer.txt',contents['rich_runtime'],[(18,28),(548,615),(890,898)])
write_excerpt('candidate-input-facade-paste.txt',contents['input_facade'],[(1155,1175)])
write_excerpt('candidate-conversation-stores.txt',contents['stores'],[(1,125)])
# oracle excerpts, exact current oracle commit recorded
oracle_head=sh(['git','rev-parse','HEAD'],cwd=ORACLE).strip()
def reado(p): return pathlib.Path(ORACLE,p).read_text()
oracle_specs=[
 ('oracle-machine.txt','packages/client/ui-conversation/src/client/input/machine.ts',[(1,15),(131,153),(185,216)]),
 ('oracle-inputbar-editable.txt','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',[(154,174)]),
 ('oracle-contenteditable.txt','packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx',[(25,50)]),
 ('oracle-viewbinding-paste-gate.txt','packages/client/ui-conversation/src/client/input/editor/view-binding.ts',[(155,169)]),
 ('oracle-runtime-paste.txt','packages/client/ui-conversation/src/client/input/editor/runtime.ts',[(41,55),(245,267)]),
 ('oracle-keymap-paste-files.txt','packages/client/ui-conversation/src/client/input/editor/keymap.ts',[(342,358)]),
 ('oracle-facade-submit-persistence.txt','packages/client/ui-conversation/src/client/input/facade.ts',[(336,349),(721,731),(801,814),(911,950)]),
 ('oracle-conversation-store.txt','packages/client/ui-conversation/src/client/contract/views.ts',[(18,26)]),
 ('oracle-stores.txt','packages/client/ui-conversation/src/client/stores.ts',[(18,35)]),
 ('oracle-default-views-persistence.txt','packages/client/ui-conversation/src/client/skeleton/DefaultConversationViews.tsx',[(7,32)]),
]
for name,p,ranges in oracle_specs: write_excerpt(name,reado(p),ranges)
# Mechanical checks
checks=[]
def check(id,desc,passed,evidence): checks.append({'id':id,'description':desc,'pass':bool(passed),'evidence':evidence})
main=contents['main']; cv=contents['composer_view']; ib=contents['input_bar']; ds=contents['draft_state']
check('machine-busy-derived','InputBar derives machineBusy/editable from adjudicating/submitting/sending','let editable = live && !locked && !machine_busy;' in ib,'input_bar.rs:159-166')
check('composer-input-no-editable','ComposerInput document has no editable/read-only gate','editable' not in cv and 'readonly' not in cv.lower(),'composer_view.rs has no editable/readonly occurrences')
check('paste-no-machine-gate','paste mutation path lacks machineBusy/locked refusal','"v" if shortcut' in cv and 'machineBusy' not in cv and 'machine_busy' not in cv,'composer_view.rs:203-206')
check('paste-no-placeholder-strip','live paste/Draft.insert does not strip U+FFFC or U+E100..E11D','\\u{fffc}' not in ds and 'FFFC' not in ds and 'E100' not in ds,'draft_state.rs:173-178 only normalizes CR/CRLF')
check('paste-no-file-image-entries','live paste never enumerates ClipboardEntry image/file entries','ClipboardEntry' not in cv and '.entries()' not in cv,'composer_view.rs:203-206 reads item.text() only')
check('ordinary-exact-equality-clear','ordinary accepted clear is conditional on exact current draft equality','if admitted && this.composer_draft_text(cx) == draft_text' in main,'main.rs:13676')
check('command-preclear','recognized command path clears before awaiting command outcome','input.set_draft(Draft::new(""), cx);' in main and 'session.command(line).await' in main,'main.rs:12295-12315')
check('command-okfalse-ignored','execute_command_line only handles Err and ignores Ok(false)','if let Err(error) = session.command(line).await' in main,'main.rs:12308')
check('command-attachments-absent','composer command path uses command(), not command_with_attachments()','command_with_attachments' not in main,'negative search in main.rs')
check('no-inputfacade-integration','native shell does not integrate converted InputFacade','InputFacade' not in main,'negative search in main.rs')
check('draft-rev-zero','InputBarFacts hard-code draft_rev zero','draft_rev: 0' in main,'main.rs:19047')
check('no-conversation-draft-store','native shell does not use converted per-session draft store','read_conversation_draft' not in main and 'write_conversation_draft' not in main and 'ConversationStore' not in main,'negative search in main.rs; store exists only u125a/stores.rs')
# diff relevance: capture full lane-file diff stat and focused diff hunk headers
diffstat=subprocess.run(['git','diff','--stat',PREV,COMMIT,'--']+list(candidate_files.values()),cwd=RUST,text=True,capture_output=True).stdout
(LOG/'fleet52-to-candidate-lane-files.diffstat').write_text(diffstat)
fulldiff=subprocess.run(['git','diff','--unified=8',PREV,COMMIT,'--','rust/apps/dsh-gpui/src/main.rs'],cwd=RUST,text=True,capture_output=True).stdout
(LOG/'main-fleet52-to-candidate.diff.txt').write_text(fulldiff)
# Function regions exact lines compare by regex extracted rough snippets? easiest: detect whether hunks intersect line ranges using hunk headers new starts.
hunks=[]
for m in re.finditer(r'^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@',fulldiff,re.M):
 start=int(m.group(1)); count=int(m.group(2) or '1'); hunks.append((start,start+count-1))
regions={'submit-routing':(5160,5225),'execute-command':(12295,12316),'ordinary-admission':(13530,13688),'input-facts':(19042,19056),'session-install':(1872,1925),'new-session-draft':(10961,11067)}
region_overlap={k:[x for x in hunks if not (x[1]<a or x[0]>b)] for k,(a,b) in regions.items()}
static={
 'generated_utc':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),
 'candidate_commit':COMMIT,'previous_central_candidate':PREV,'oracle_head':oracle_head,
 'rust_repo':RUST,'typescript_oracle':ORACLE,
 'candidate_file_hashes':hashes,'previous_file_hashes':prevhash,
 'unchanged_lane_files_since_previous_candidate':[p for p in candidate_files.values() if hashes.get(p)==prevhash.get(p)],
 'changed_lane_files_since_previous_candidate':[p for p in candidate_files.values() if hashes.get(p)!=prevhash.get(p)],
 'main_diff_hunk_new_ranges':hunks,
 'lane_relevant_region_diff_overlap':region_overlap,
 'mechanical_checks':checks,
 'excerpt_files':sorted(p.name for p in EX.iterdir() if p.is_file()),
}
(ART/'static-analysis.json').write_text(json.dumps(static,indent=2,sort_keys=True)+'\n')
print(json.dumps({'checks_failed':[c['id'] for c in checks if not c['pass']], 'changed':static['changed_lane_files_since_previous_candidate'], 'overlap':region_overlap, 'oracle':oracle_head},indent=2))
