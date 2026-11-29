import hashlib, json, os, subprocess, datetime
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/attachment-paste-drop-residual')
R='/Users/devin/repos/deepseek-harness-gpui'
O='/Users/devin/repos/deepseek-harness'
C='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
OLD='94dca89161d346718661593dcac0d0b06be36273'
now=datetime.datetime.now(datetime.timezone.utc).isoformat()

def sh(cmd, check=True):
    p=subprocess.run(cmd,shell=True,text=True,capture_output=True)
    if check and p.returncode: raise RuntimeError(cmd+'\n'+p.stderr)
    return p.stdout

def gitshow(rev,path):
    return subprocess.run(['git','-C',R,'show',f'{rev}:{path}'],capture_output=True).stdout

def lines_blob(blob,start,end):
    lines=blob.decode().splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(start,min(end,len(lines))+1))

def excerpt(title,path,ranges):
    blob=gitshow(C,path)
    return '\n## '+title+' — '+path+' @ '+C+'\n'+''.join('\n### lines %d-%d\n'% (a,b)+lines_blob(blob,a,b) for a,b in ranges)+'\n'

rust_parts=[]
rust_parts.append(excerpt('focused composer paste handles only clipboard text','rust/crates/ui-prelude/src/composer_view.rs',[(191,208)]))
rust_parts.append(excerpt('dead document paste router policy','rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs',[(1,52),(120,156)]))
rust_parts.append(excerpt('oracle-shaped keymap paste routing exists only platform-neutrally','rust/crates/client/ui-conversation/src/units/u121b/keymap.rs',[(327,356)]))
rust_parts.append(excerpt('correct drop capability derivation is not consumed by shell drop wiring','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',[(228,247)]))
rust_parts.append(excerpt('dead oracle-shaped file/path classifier','rust/crates/client/ui-conversation/src/units/u121a/apply.rs',[(552,615)]))
rust_parts.append(excerpt('composer-container-only GPUI drop adapters','rust/apps/dsh-gpui/src/main.rs',[(19750,19764),(20285,20299)]))
rust_parts.append(excerpt('production shell path intake bypasses references and admission gate','rust/apps/dsh-gpui/src/main.rs',[(13213,13336)]))
rust_parts.append(excerpt('native attachment state erases refusal classification','rust/apps/dsh-gpui/src/main.rs',[(1443,1474),(1507,1569),(13148,13181)]))
rust_parts.append(excerpt('upload settlement and progress projection','rust/apps/dsh-gpui/src/main.rs',[(7327,7370),(13437,13467),(13554,13614)]))
rust_parts.append(excerpt('document surface/drop methods exist but have no GPUI production callers','rust/crates/client/ui-attachment/src/units/u146a/mod.rs',[(134,182),(184,245)]))
rust_parts.append(excerpt('attachment view refusal tooltip, overlay, and wheel bypass','rust/crates/client/ui-attachment/src/units/u146a/view.rs',[(230,264),(688,713),(1235,1243),(1284,1310),(1367,1384)]))
rust_parts.append(excerpt('pure wheel helper correct but bypassed','rust/crates/client/ui-attachment/src/units/u146a/mod.rs',[(477,501)]))
rust_parts.append(excerpt('legacy image object publication and oracle-shaped immutable file publication','rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs',[(104,148),(240,372),(438,496),(630,678),(725,779)]))
rust_parts.append(excerpt('canonical store remains production-reachable','rust/apps/web/src/command_plane.rs',[(842,850)]))
(ART/'rust-excerpts.txt').write_text(''.join(rust_parts))

oracle_parts=[]
def oracle_excerpt(title,path,ranges):
    lines=(Path(O)/path).read_text().splitlines()
    s='\n## '+title+' — '+path+' (oracle HEAD)\n'
    for a,b in ranges:
        s+='\n### lines %d-%d\n'%(a,b)+''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(a,min(b,len(lines))+1))
    return s+'\n'
oracle_parts.append(oracle_excerpt('clipboard files and document paste router','packages/client/ui-conversation/src/client/input/file-intake.ts',[(13,34),(41,99)]))
oracle_parts.append(oracle_excerpt('composer keymap routes clipboard files before text','packages/client/ui-conversation/src/client/input/editor/keymap.ts',[(342,358)]))
oracle_parts.append(oracle_excerpt('desktop path classification and reference chips','packages/client/ui-conversation/src/client/apply.ts',[(496,538)]))
oracle_parts.append(oracle_excerpt('document-wide drop listeners','packages/client/ui-attachment/src/client/drop-events.ts',[(24,94)]))
oracle_parts.append(oracle_excerpt('drop overlay and refusal pinning/retry split','packages/client/ui-attachment/src/client/ComposerAttachments.tsx',[(45,61),(87,118)]))
oracle_parts.append(oracle_excerpt('pure horizontal wheel remains native','packages/client/ui-attachment/src/AttachmentRail.tsx',[(100,122)]))
oracle_parts.append(oracle_excerpt('canonical filename leaf/object/alias layout','packages/attachment/attachment-local/src/file-store.ts',[(47,85),(93,140)]))
oracle_parts.append(oracle_excerpt('immutable object durability/dedup contract','packages/attachment/attachment-local/src/store.ts',[(190,227),(349,381)]))
(ART/'oracle-excerpts.txt').write_text(''.join(oracle_parts))

# Exact dependency excerpts from the declared gpui 0.2.2 source already present in Cargo's registry.
G=Path('/Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2')
dep=''
for title,rel,ranges in [
 ('clipboard representation','src/platform.rs',[(1502,1515)]),
 ('macOS clipboard reader supports text/images only','src/platform/mac/platform.rs',[(1102,1136)]),
 ('tooltip is hover-driven and non-hoverable tooltips hide on mouse-out','src/elements/div.rs',[(536,553),(2817,2828)])]:
    lines=(G/rel).read_text().splitlines(); dep+='\n## '+title+' — gpui-0.2.2/'+rel+'\n'
    for a,b in ranges: dep+='\n### lines %d-%d\n'%(a,b)+''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(a,b+1))
(ART/'gpui-dependency-excerpts.txt').write_text(dep)

ug=[]
for label,pat in [
 ('ComposerFileIntake production usage','ComposerFileIntake'),
 ('classify_file_intake production usage','classify_file_intake'),
 ('attachment drop_items production usage','drop_items'),
 ('attachment drag_enter production usage','drag_enter'),
 ('PasteImages production usage','PasteImages'),
 ('GPUI ExternalPaths drop sites','on_drop::<gpui::ExternalPaths>'),
 ('standalone file-drag overlay usage','render_file_drag_overlay')]:
    p=subprocess.run(['git','-C',R,'grep','-n',pat,C,'--','rust'],text=True,capture_output=True)
    ug.append(f'## {label}\ncommand: git -C {R} grep -n {pat!r} {C} -- rust\nexit={p.returncode}\n{p.stdout}{p.stderr}\n')
(ART/'usage-grep.txt').write_text('\n'.join(ug))

files=['rust/crates/ui-prelude/src/composer_view.rs','rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs','rust/crates/client/ui-conversation/src/units/u121b/keymap.rs','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','rust/crates/client/ui-conversation/src/units/u121a/apply.rs','rust/crates/client/ui-attachment/src/units/u146a/mod.rs','rust/crates/client/ui-attachment/src/units/u146a/view.rs','rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs','rust/apps/dsh-gpui/src/main.rs']
facts={'generated_at':now,'candidate':C,'fleet45_candidate':OLD,'oracle_head':sh(f'git -C {O} rev-parse HEAD').strip(),'files':[]}
for f in files:
    row={'path':f}
    blobs={}
    for name,rev in [('fleet45',OLD),('candidate',C)]:
        b=gitshow(rev,f); blobs[name]=b
        row[name]={'sha256':hashlib.sha256(b).hexdigest(),'bytes':len(b),'lines':len(b.decode().splitlines())}
    row['byte_identical_to_fleet45']=blobs['fleet45']==blobs['candidate']
    facts['files'].append(row)
facts['focused_diff_stat']=sh(f'git -C {R} diff --stat {OLD} {C} -- ' + ' '.join(files))
(ART/'revision-facts.json').write_text(json.dumps(facts,indent=2))
(ART/'revision-facts.txt').write_text(json.dumps(facts,indent=2))

manifest=json.loads(Path('/Users/devin/dsh-fleet51-runtime/build-manifest.json').read_text())
bv={'verified_at':now,'manifest_path':'/Users/devin/dsh-fleet51-runtime/build-manifest.json','manifest':manifest,'binaries':{}}
for key,file in [('dsh','/tmp/dshcentralrel-target/release/dsh'),('dsh_gpui','/tmp/dshcentralrel-target/release/dsh-gpui')]:
    data=Path(file).read_bytes(); st=os.stat(file)
    actual=hashlib.sha256(data).hexdigest(); mt=datetime.datetime.fromtimestamp(st.st_mtime,datetime.timezone.utc).isoformat()
    exp=manifest['files']['dsh-gpui' if key=='dsh_gpui' else 'dsh']
    bv['binaries'][key]={'path':file,'sha256':actual,'sha256_matches_manifest':actual==exp['sha256'],'size':st.st_size,'size_matches_manifest':st.st_size==exp['size'],'mtime_utc':mt,'manifest_mtime':exp['mtime'],'mtime_matches_manifest_string':mt==exp['mtime']}
bv['candidate_matches_manifest']=manifest.get('candidate_commit')==C
bv['mtime_note']='Both sha256 and sizes match. Manifest mtime strings are later than actual filesystem mtimes for both binaries; no process was launched, so this did not affect runtime evidence.'
(ART/'binary-verification.json').write_text(json.dumps(bv,indent=2))

runtime={'status':'blocked-lock-contention-static-conclusive','performed':False,'lock_path':'/tmp/dsh51-runtime-lock','lock_acquired':False,'observations':[{'utc':'2026-11-29T09:29Z (approximate; shell output captured immediately after owner transition)','result':'mkdir failed; owner lane=memory-payload-node-attribution pid=79016 acquired=2026-11-29T09:29:33Z'}],'launch_time':'','screenshot_time':'','justification':'Static exact-candidate evidence conclusively proves missing paste production wiring, dead classifiers/routers/overlays, wrong production branches, and refusal erasure. Runtime observation could not contradict source-proven absence; the shared runtime lock was owned by another lane and was never stolen.'}
(ART/'runtime-summary.json').write_text(json.dumps(runtime,indent=2))
(ART/'runtime-lock.log').write_text('2026-11-29T09:29Z mkdir /tmp/dsh51-runtime-lock failed; owner file:\nlane=memory-payload-node-attribution\npid=79016\nacquired=2026-11-29T09:29:33Z\nNo lock was stolen and no dsh/dsh-gpui process was launched.\n')

defects=[
 {'id':'AP-1','severity':'major','classification':'residual-expanded; image paste is a regression from the fleet45 fixed surface','title':'Clipboard file/image paste does not produce composer attachments','oracle':['packages/client/ui-conversation/src/client/input/file-intake.ts:21-34','packages/client/ui-conversation/src/client/input/editor/keymap.ts:342-358'],'evidence':['rust/crates/ui-prelude/src/composer_view.rs:203-207','rust/crates/client/ui-conversation/src/units/u121b/keymap.rs:327-356','usage-grep.txt: PasteImages/handle_paste have no production callers','gpui-0.2.2/src/platform.rs:1502-1515','gpui-0.2.2/src/platform/mac/platform.rs:1102-1136'],'reproduction':'Copy a PNG, PDF, or folder in Finder and press Cmd+V in the focused composer. Oracle intake creates an image/file/folder attachment or reference. Candidate handles only item.text() and inserts text; its oracle-shaped file paste keymap is never called. GPUI clipboard entries expose only strings/images and no generic file/directory objects.'},
 {'id':'AP-2','severity':'major','classification':'residual','title':'No document-level paste routing to the main or most-recent composer is wired','oracle':['packages/client/ui-conversation/src/client/input/file-intake.ts:41-99'],'evidence':['rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs:1-5,120-156','rust/crates/client/ui-conversation/src/units/u119a/slots.rs:913-928','usage-grep.txt: ComposerFileIntake appears only in definitions/types/tests/exports'],'reproduction':'Copy an image or file, focus the transcript/non-editable area, and press Cmd+V. Oracle routes the clipboard files to the most-recent accepting composer or main composer. Candidate has no GPUI document adapter/listener or production registration, so nothing reaches intake.'},
 {'id':'AP-3','severity':'major','classification':'residual-narrowed/changed; composer-container drops now exist, document overlay workflow remains absent','title':'Document-wide drop recognition, oracle overlay, and blocked feedback are still unwired','oracle':['packages/client/ui-attachment/src/client/drop-events.ts:24-94','packages/client/ui-attachment/src/client/ComposerAttachments.tsx:45-61'],'evidence':['rust/apps/dsh-gpui/src/main.rs:19750-19764,20285-20299','rust/crates/client/ui-attachment/src/units/u146a/mod.rs:184-245','rust/crates/client/ui-attachment/src/units/u146a/view.rs:230-264,1367-1384','rust/crates/client/ui-file-drag/src/units/u168a/mod.rs:57-100','usage-grep.txt: drag_enter/drop_items/render_file_drag_overlay have no production callers'],'reproduction':'Drag a file over the transcript/window outside the bottom/hero composer container. Oracle immediately shows a full-window accept or blocked overlay and dropping is document-level. Candidate only attaches two composer-container wrappers with a blue drag_over background; transcript/window drops are ignored and blocked intake has no overlay state.'},
 {'id':'AP-4','severity':'major','classification':'residual','title':'Desktop path-reference classification is bypassed; directories silently vanish and reference chips are not produced','oracle':['packages/client/ui-conversation/src/client/apply.ts:496-538'],'evidence':['rust/crates/client/ui-conversation/src/units/u121a/apply.rs:563-615','usage-grep.txt: classify_file_intake only definition/test','rust/apps/dsh-gpui/src/main.rs:13250-13335'],'reproduction':'Drop /tmp/report.pdf and /tmp/folder onto the composer. Oracle inserts absolute-path file/folder reference chips for path-bearing non-images/directories and uploads only images/pathless files. Candidate uploads the PDF bytes and silently skips the directory with path.is_dir() continue.'},
 {'id':'AP-5','severity':'major','classification':'residual-expanded; pinning remains absent and refusal classification is now erased before projection','title':'Host-refusal failure states are misclassified as retryable and cannot be click/tap pinned','oracle':['packages/client/ui-attachment/src/client/ComposerAttachments.tsx:87-118'],'evidence':['rust/crates/client/file-upload/src/units/u167a/error.rs:13-36','rust/apps/dsh-gpui/src/main.rs:1465-1473,1509-1568,13157-13168','rust/crates/client/ui-attachment/src/units/u146a/view.rs:688-713,1235-1243','gpui-0.2.2/src/elements/div.rs:536-553,2817-2828'],'reproduction':'Cause a Host image refusal (for example an unsupported/refused image). Oracle renders a nonretryable warning whose refusal explanation is pinned by click/tap. Candidate reduces the structured RemoteError to error.message, always projects Failed{retryable:true}, sets image refusal=None, and even manual refusal projections use only a hover tooltip.'},
 {'id':'AP-6','severity':'major','classification':'residual-narrowed; verbatim file storage fixed, normalized image object publication still diverges','title':'Canonical image object publication still lacks digest-verified dedup, read-only mode, and durable directory publication','oracle':['packages/attachment/attachment-local/src/store.ts:190-227,349-381','packages/attachment/attachment-local/src/file-store.ts:93-140'],'evidence':['rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs:104-148,240-372,630-678,725-779','rust/apps/web/src/command_plane.rs:842-850'],'reproduction':'Corrupt an existing normalized image object and save the same normalized bytes again. Oracle digest-verifies EEXIST and returns ATTACHMENT_CORRUPT through publishImmutableObject; candidate publish_object returns success merely because metadata exists. Its image path also skips chmod 0400 and parent-directory sync. The file/file-objects/files/<digest>/<name> alias path is now oracle-shaped and passes static inspection.'},
 {'id':'AP-7','severity':'minor','classification':'residual','title':'Pure-horizontal wheel pans over the chip rail are consumed','oracle':['packages/client/ui-attachment/src/AttachmentRail.tsx:100-122'],'evidence':['rust/crates/client/ui-attachment/src/units/u146a/mod.rs:477-501','rust/crates/client/ui-attachment/src/units/u146a/view.rs:1284-1310'],'reproduction':'Use a pure horizontal trackpad pan at either end of an overflowing attachment rail. Oracle returns when deltaY===0 so the gesture stays native/chains. Candidate special-cases delta_y==0 to Some(delta_x), scrolls, and calls stop_propagation.'},
 {'id':'AP-8','severity':'major','classification':'residual cross-lane intake-gate defect, reconfirmed at this candidate','title':'GPUI drop intake bypasses locked/machine-busy/admission state even though the correct gate exists','oracle':['packages/client/ui-conversation/src/client/apply.ts:498-532','packages/client/ui-attachment/src/client/drop-events.ts:24-94'],'evidence':['rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:242-246','rust/apps/dsh-gpui/src/main.rs:13213-13335,19757-19763,20292-20298'],'reproduction':'While the composer is locked, adjudicating/submitting/sending, or machine-busy, drop a file onto the composer container. Oracle canAcceptDrop/apply refuses and shows blocked feedback. Candidate computes can_accept_drop in the pure input derivation but never consults it in either drop adapter or intake_composer_paths; only the noncontinuable-subagent case is refused.'}
]
(ART/'defects.json').write_text(json.dumps(defects,indent=2))
matrix=[
 {'surface':'focused composer image paste','fleet45':'pass/partial fixed','candidate':'fail-regression (AP-1)'},
 {'surface':'clipboard generic file/directory paste','fleet45':'fail-residual','candidate':'fail-residual-expanded (AP-1)'},
 {'surface':'document-level paste router','fleet45':'fail-residual','candidate':'fail-residual (AP-2)'},
 {'surface':'drop directly on composer container','fleet45':'partial card-local','candidate':'partial-pass-static: container adapter exists, but classification/gates wrong (AP-3/AP-4/AP-8)'},
 {'surface':'document-wide drop overlay/blocked feedback','fleet45':'fail-residual','candidate':'fail-residual-narrowed (AP-3)'},
 {'surface':'desktop file/folder reference chips','fleet45':'fail-residual','candidate':'fail-residual (AP-4)'},
 {'surface':'upload progress chip rendering','fleet45':'pass-static','candidate':'pass-static-still-present'},
 {'surface':'failure chip retry/refusal semantics','fleet45':'fail-residual pinning','candidate':'fail-residual-expanded (AP-5)'},
 {'surface':'verbatim file canonical layout/aliases/dedup/integrity/durability','fleet45':'fail-residual','candidate':'pass-static-fixed'},
 {'surface':'normalized image canonical object publication','fleet45':'fail-residual as part of AP-6','candidate':'fail-residual-narrowed (AP-6)'},
 {'surface':'pure-horizontal rail wheel chaining','fleet45':'fail-residual','candidate':'fail-residual (AP-7)'},
 {'surface':'noncontinuable-subagent intake refusal','fleet45':'fail cross-lane','candidate':'partial-pass-static: explicit refusal exists at main.rs:13235-13249'},
 {'surface':'locked/machine-busy/admission drop gate','fleet45':'fail cross-lane','candidate':'fail-residual (AP-8)'},
 {'surface':'attachment submission is not text-only','fleet45':'pass-fixed','candidate':'pass-static-still-fixed at main.rs:13571-13614'},
 {'surface':'runtime GUI probe','fleet45':'blocked lock contention','candidate':'blocked lock contention; static proof conclusive'}]
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2))
summary={'lane':'attachment-paste-drop-residual','status':'fail','central_commit':C,'artifact_dir':str(ART),'generated_at':now,'binary_built_at':manifest.get('built_at',''),'defect_count':len(defects),'defects':defects,'pass_fail_matrix':matrix,'runtime':runtime,'binary_sha256_verified':bv['binaries'],'fleet45_overlap_classification':{'D1_composer_integration_absent':'changed/regressed: drop staging exists, but focused image paste regressed','D2_paste_discards_clipboard_files':'residual-expanded (AP-1/AP-2)','D3_no_composer_drop_adapter':'residual-narrowed (AP-3)','D4_text_only_submission':'fixed/still fixed','D5_static_indeterminate_progress':'fixed/still fixed','D6_refusal_pinning':'residual-expanded (AP-5)','D7_file_dedup_storage':'partially fixed/residual-narrowed (AP-6)','fleet44_AP7_rail_wheel_risk':'residual (AP-7)','cross_lane_locked_busy_drop_gate':'residual (AP-8)'},'summary':'FAIL: 8 defects. File canonical storage is substantially fixed and composer-container drop staging exists, but clipboard file/image paste regressed or remains impossible, document paste/drop wiring is absent, path references/directories are wrong, refusal failure states are erased/non-pinnable, image storage publication remains weak, horizontal rail chaining is wrong, and drop admission gates are bypassed.'}
(ART/'result.json').write_text(json.dumps(summary,indent=2))
commands='''# exact command shapes used (read-only validation; $ART is this artifact directory)
mkdir -p $ART
cat /Users/devin/dsh-fleet51-runtime/build-manifest.json
shasum -a256 /tmp/dshcentralrel-target/release/dsh /tmp/dshcentralrel-target/release/dsh-gpui
stat -f '%N size=%z mtime=%Sm' -t '%Y-%m-%dT%H:%M:%S%z' /tmp/dshcentralrel-target/release/dsh /tmp/dshcentralrel-target/release/dsh-gpui
git -C /Users/devin/repos/deepseek-harness-gpui cat-file -e 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0^{commit}
git -C /Users/devin/repos/deepseek-harness-gpui diff --stat 94dca89161d346718661593dcac0d0b06be36273 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0 -- <focused files>
git -C /Users/devin/repos/deepseek-harness-gpui show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path> | nl -ba | sed -n <range>
git -C /Users/devin/repos/deepseek-harness-gpui grep -n <pattern> 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0 -- rust
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
nl -ba /Users/devin/repos/deepseek-harness/<oracle-path> | sed -n <range>
nl -ba /Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/<path> | sed -n <range>
mkdir /tmp/dsh51-runtime-lock   # attempted once; failed because another lane owned it; never stolen
python3 $ART/generate-evidence.py
'''
(ART/'commands.txt').write_text(commands)
print(json.dumps({'written':str(ART),'at':now,'defects':len(defects)}))
