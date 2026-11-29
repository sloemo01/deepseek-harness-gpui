#!/usr/bin/env python3
"""Generate exact-candidate static synchronization evidence for fleet60 lane.
Rust content is read only through `git show <candidate>:path`; oracle content is read
read-only from /Users/devin/repos/deepseek-harness. No product source is modified.
"""
import hashlib, json, os, subprocess, textwrap
from datetime import datetime, timezone
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/sync-terminal-settings-residual')
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE=Path('/Users/devin/repos/deepseek-harness')
FLEET58='725e33f29b3c3e336fa9aade145c7de68d95701b'
NEW='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
RUNTIME=Path('/Users/devin/dsh-fleet60-runtime')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def sh(args,cwd=None): return subprocess.check_output(args,cwd=cwd,text=True,stderr=subprocess.DEVNULL)
def gitshow(commit,path): return subprocess.check_output(['git','-C',RUST,'show',f'{commit}:{path}'])
def gitlines(commit,path): return gitshow(commit,path).decode().splitlines()
def sha(b): return hashlib.sha256(b).hexdigest()
def write(path,text): path.parent.mkdir(parents=True,exist_ok=True); path.write_text(text)

oracle_head=sh(['git','rev-parse','HEAD'],cwd=ORACLE).strip()
oracle_dirty=bool(sh(['git','status','--porcelain=v1'],cwd=ORACLE).strip())

def excerpt_rust(name,path,ranges,commit=NEW):
    data=gitlines(commit,path)
    out=[f'# exact candidate {commit}:{path}']
    for a,b in ranges:
        out.append(f'\n# lines {a}-{b}')
        for i in range(a,min(b,len(data))+1): out.append(f'{i:6d}\t{data[i-1]}')
    write(ART/'excerpts'/name,'\n'.join(out)+'\n')

def excerpt_oracle(name,path,ranges):
    p=ORACLE/path; data=p.read_text().splitlines()
    out=[f'# oracle /Users/devin/repos/deepseek-harness/{path}',f'# oracle worktree HEAD {oracle_head} dirty={oracle_dirty}']
    for a,b in ranges:
        out.append(f'\n# lines {a}-{b}')
        for i in range(a,min(b,len(data))+1): out.append(f'{i:6d}\t{data[i-1]}')
    write(ART/'excerpts'/name,'\n'.join(out)+'\n')

write(ART/'candidate-commit.txt',NEW+'\n')
write(ART/'fleet58-baseline-commit.txt',FLEET58+'\n')
write(ART/'oracle-revision.txt',json.dumps({'head':oracle_head,'dirty':oracle_dirty},indent=2)+'\n')

# Exact candidate excerpts. Ranges are current at d6e23593 and include enough
# surrounding context to audit ownership, reconnect, generation, and publication order.
excerpt_rust('rust-remote-session-event-stream.txt','rust/apps/dsh-gpui/src/remote.rs',[(681,705),(749,865),(868,956)])
excerpt_rust('rust-session-control-rebaseline.txt','rust/crates/api/session-controller/src/units/u003/session.rs',[(672,710),(980,1005),(1081,1118),(1308,1315),(1680,1699)])
excerpt_rust('rust-session-manager-connected.txt','rust/crates/api/session-controller/src/units/u003/manager.rs',[(879,907)])
excerpt_rust('rust-assistant-stream-fold.txt','rust/crates/api/session-controller/src/units/u003/assistant_stream.rs',[(121,245)])
excerpt_rust('rust-assistant-wire-revisions.txt','rust/crates/api/session-controller/src/units/u003/wire.rs',[(830,940)])
excerpt_rust('rust-event-window-incremental-update.txt','rust/crates/api/session-controller/src/units/u003/events.rs',[(115,184),(204,290),(292,345)])
excerpt_rust('rust-main-host-event-listener.txt','rust/apps/dsh-gpui/src/main.rs',[(3435,3510),(5638,5665),(6868,6960),(7139,7229),(7312,7328),(8922,8941)])
excerpt_rust('rust-main-incremental-transcript-update.txt','rust/apps/dsh-gpui/src/main.rs',[(1631,1685),(1866,1975),(5155,5195),(9673,9738)])
excerpt_rust('rust-select-model-wire-contract.txt','rust/crates/client/ui-model-selection/src/units/u142b/mod.rs',[(653,707),(2088,2135)])
excerpt_rust('rust-questions-waterfall.txt','rust/apps/dsh-gpui/src/questions.rs',[(46,128)])
excerpt_rust('rust-question-waterfall-contract.txt','rust/crates/client/ui-user-questions/src/units/u123c/contract.rs',[(342,435),(821,849)])
excerpt_rust('rust-models-settings-loading.txt','rust/apps/dsh-gpui/src/models_settings.rs',[(2478,2570),(2788,2820)])
excerpt_rust('rust-models-host-invalidation-bridge.txt','rust/apps/dsh-gpui/src/models_host.rs',[(237,357),(497,516)])
excerpt_rust('rust-terminal-create-close-dispose.txt','rust/crates/api/terminal-controller/src/units/u004c/model.rs',[(692,766)])
excerpt_rust('rust-terminal-attachment-detach-drop.txt','rust/crates/api/terminal-controller/src/units/u004b/terminal.rs',[(221,271),(787,849)])
excerpt_rust('rust-remote-event-downlink-parser.txt','rust/crates/client/ui-core/src/interaction.rs',[(49,132)])
excerpt_rust('rust-web-client-approval-question-comparison.txt','rust/crates/client/web/src/browser_app.rs',[(3368,3575)])
excerpt_rust('rust-remote-connection-addition.txt','rust/apps/dsh/src/desktop_remote.rs',[(188,246),(839,890)])

# TypeScript/React oracle excerpts at current oracle line numbers.
excerpt_oracle('oracle-remote-stream-reconnect.txt',Path('packages/api/gateway/src/client/remote-stream.ts'),[(1,170)])
excerpt_oracle('oracle-journal-stream-restart-dispose-repair.txt',Path('packages/api/gateway/src/client/journal-stream.ts'),[(214,450),(541,565)])
excerpt_oracle('oracle-session-transport-revision-buffer.txt',Path('packages/api/session-controller/src/client/transport.ts'),[(190,285)])
excerpt_oracle('oracle-remote-events-waterfall-result.txt',Path('packages/api/gateway/src/client/remote-events.ts'),[(72,260)])
excerpt_oracle('oracle-gateway-waterfall-delivery-settlement.txt',Path('packages/api/gateway/src/index.ts'),[(630,704)])
excerpt_oracle('oracle-terminal-close-dispose.txt',Path('packages/api/terminal-controller/src/client/model.ts'),[(304,345)])
excerpt_oracle('oracle-terminal-attachment-finally.txt',Path('packages/api/terminal-controller/src/terminal.ts'),[(93,125)])
excerpt_oracle('oracle-model-service-invalidation-reset.txt',Path('packages/client/ui-model-selection/src/client/service.ts'),[(43,75)])
excerpt_oracle('oracle-model-catalog-generation.txt',Path('packages/client/ui-model-selection/src/client/catalog.ts'),[(43,107)])
excerpt_oracle('oracle-model-directory-select-reset.txt',Path('packages/client/ui-model-selection/src/client/directory.ts'),[(85,150)])
excerpt_oracle('oracle-model-select-effort-omit.txt',Path('packages/client/ui-model-selection/src/client/ModelSelect.tsx'),[(426,442)])
excerpt_oracle('oracle-llm-reasoning-null-validation.txt',Path('packages/llm/llm/src/index.ts'),[(893,925)])
excerpt_oracle('oracle-settings-models-invalidation.txt',Path('packages/client/ui-settings-models/src/client/index.ts'),[(58,64),(121,139)])
excerpt_oracle('oracle-user-questions-wait-claim.txt',Path('packages/client/ui-user-questions/src/client/index.ts'),[(213,281)])
excerpt_oracle('oracle-user-questions-wait-contract.txt',Path('packages/interaction/user-questions/src/types.ts'),[(147,169)])

implicated=[
'rust/apps/dsh-gpui/src/remote.rs','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/src/questions.rs','rust/apps/dsh-gpui/src/models_settings.rs','rust/apps/dsh-gpui/src/models_host.rs',
'rust/crates/api/session-controller/src/units/u003/session.rs','rust/crates/api/session-controller/src/units/u003/manager.rs','rust/crates/api/session-controller/src/units/u003/assistant_stream.rs','rust/crates/api/session-controller/src/units/u003/wire.rs','rust/crates/api/session-controller/src/units/u003/events.rs','rust/crates/api/session-controller/src/units/u003/mod.rs',
'rust/crates/api/terminal-controller/src/units/u004c/model.rs','rust/crates/api/terminal-controller/src/units/u004b/terminal.rs','rust/crates/client/ui-core/src/interaction.rs','rust/crates/client/ui-model-selection/src/units/u142b/mod.rs','rust/crates/client/web/src/browser_app.rs',
'rust/crates/api/session-controller/src/units/u002/projection_publication.rs','rust/apps/dsh/src/desktop_remote.rs','rust/crates/boot/app-boot/src/units/u093a/remote_connection.rs']
rows=[]
for f in implicated:
    try: oldb=gitshow(FLEET58,f)
    except subprocess.CalledProcessError: oldb=None
    try: newb=gitshow(NEW,f)
    except subprocess.CalledProcessError: newb=None
    rows.append({'path':f,'fleet58_sha256':sha(oldb) if oldb is not None else None,'candidate_sha256':sha(newb) if newb is not None else None,'byte_identical':oldb==newb,'candidate_bytes':len(newb) if newb is not None else None})
write(ART/'source-object-hashes.json',json.dumps({'fleet58_baseline_commit':FLEET58,'candidate_commit':NEW,'rows':rows},indent=2)+'\n')
with open(ART/'blob-comparison-fleet58-to-candidate.txt','w') as fh:
    for r in rows: fh.write(f"{'SAME' if r['byte_identical'] else 'DIFF'} {r['path']} fleet58={r['fleet58_sha256'][:16] if r['fleet58_sha256'] else 'missing'} candidate={r['candidate_sha256'][:16] if r['candidate_sha256'] else 'missing'} bytes={r['candidate_bytes']}\n")

for spec,outname in [
    (['git','-C',RUST,'diff','--stat',FLEET58,NEW],'diffstat-fleet58-to-candidate-full.txt'),
    (['git','-C',RUST,'diff','--name-status',FLEET58,NEW],'diff-names-fleet58-to-candidate-full.txt'),
    (['git','-C',RUST,'diff','--unified=12',FLEET58,NEW,'--','rust/apps/dsh-gpui/src/main.rs'],'diff-fleet58-to-candidate-main.txt'),
    (['git','-C',RUST,'diff','--unified=12',FLEET58,NEW,'--','rust/crates/api/session-controller/src/units/u003/events.rs','rust/crates/api/session-controller/src/units/u003/mod.rs'],'diff-fleet58-to-candidate-event-window.txt'),
    (['git','-C',RUST,'diff','--unified=10',FLEET58,NEW,'--','rust/apps/dsh/src/desktop_remote.rs','rust/apps/web/src/backend.rs','rust/apps/web/src/permission_plane.rs','rust/apps/web/src/workspace_changes.rs','rust/crates/client/web/src/browser_app.rs'],'diff-fleet58-to-candidate-adjacent-features.txt'),
]:
    try: txt=subprocess.check_output(spec,text=True,stderr=subprocess.STDOUT)
    except subprocess.CalledProcessError as e: txt=e.output
    write(ART/outname,txt)

# Exact positive/negative grep evidence at the candidate.
def grep_file(path,terms):
    lines=gitlines(NEW,path)
    return {term:[{'line':i,'text':line.strip()} for i,line in enumerate(lines,1) if term in line] for term in terms}
grep_specs=[]
for path,terms in [
('rust/apps/dsh-gpui/src/remote.rs',['failed','restart','buffer_older','session/follow carrier disconnected','task.abort','subscribe()','reconnect']),
('rust/crates/api/session-controller/src/units/u003/events.rs',['update_since','TransientTail','last_non_transient_revision','revision']),
('rust/crates/api/session-controller/src/units/u003/assistant_stream.rs',['revision','Rebaseline']),
('rust/apps/dsh-gpui/src/main.rs',['resetConnected','resetGeneration','reasoningEffort','settings/document-updated','connection/reset','refresh_model_catalog','request_settings_describe','ModelsSettingsStore::new','build_models_store','NativeModelsHost::new']),
('rust/apps/dsh-gpui/src/questions.rs',['attachWait','attach_wait','timed','callId','approval/request','user-questions/request','$events/result']),
('rust/apps/dsh-gpui/src/models_settings.rs',['settings/document-updated','credentials/record-updated','credentials/reference-updated','llm/adapters-updated','connection/reset','ensure_loaded']),
('rust/apps/dsh-gpui/src/models_host.rs',['settings/document-updated','credentials/record-updated','credentials/reference-updated','llm/adapters-updated','ready','spawn_invalidation_bridge','refresh_if_loaded']),
]: grep_specs.append({'path':path,'terms':grep_file(path,terms)})
with open(ART/'negative-positive-grep-evidence.txt','w') as fh:
    for block in grep_specs:
        fh.write(f"## {block['path']}\n")
        for term,hits in block['terms'].items():
            fh.write(f"TERM {term!r}: {len(hits)} hit(s)\n")
            for hit in hits[:60]: fh.write(f"  {hit['line']}: {hit['text']}\n")
        fh.write('\n')
write(ART/'grep-evidence.json',json.dumps({'candidate_commit':NEW,'blocks':grep_specs},indent=2)+'\n')

# Post-fleet58 feature overlap scan. This is mechanical evidence for whether
# the announced candidate features intersect lane repair seams.
changed=(subprocess.check_output(['git','-C',RUST,'diff','--name-only',FLEET58,NEW],text=True)).splitlines()
repair_terms=['session/follow','buffer_older','resetGeneration','resetConnected','attachWait','userQuestions/attachWait','terminal/attach','terminal/watch','approval/request','settings/document-updated','connection/reset','remote.mux','update_since','TransientTail']
feature_rows=[]
for path in changed:
    if not path.startswith('rust/'): continue
    try: text=gitshow(NEW,path).decode()
    except Exception: continue
    hits=[]
    for term in repair_terms:
        lines=[i for i,line in enumerate(text.splitlines(),1) if term in line]
        if lines: hits.append({'term':term,'lines':lines[:30],'count':len(lines)})
    feature_rows.append({'path':path,'repair_term_hits':hits})
write(ART/'post-fleet58-feature-overlap.json',json.dumps({'baseline':FLEET58,'candidate':NEW,'changed_files':changed,'repair_terms':repair_terms,'rows':feature_rows},indent=2)+'\n')

# Focused static analysis facts used by the pass/fail matrix.
facts={
 'remote_rs': grep_file('rust/apps/dsh-gpui/src/remote.rs',['failed','restart','buffer_older','session/follow carrier disconnected','task.abort','reconnect']),
 'main_rs': grep_file('rust/apps/dsh-gpui/src/main.rs',['resetConnected','resetGeneration','reasoningEffort','settings/document-updated','connection/reset','refresh_model_catalog','ModelsSettingsStore::new','build_models_store','NativeModelsHost::new']),
 'questions_rs': grep_file('rust/apps/dsh-gpui/src/questions.rs',['attachWait','attach_wait','timed','callId','approval/request','user-questions/request']),
 'models_settings_rs': grep_file('rust/apps/dsh-gpui/src/models_settings.rs',['settings/document-updated','credentials/record-updated','llm/adapters-updated','connection/reset','ensure_loaded']),
 'object_hashes': rows,
}
analysis={
 'generated_at':utc(),
 'candidate_commit':NEW,
 'fleet58_baseline_commit':FLEET58,
 'oracle_head':oracle_head,
 'oracle_dirty':oracle_dirty,
 'facts':facts,
 'interpretation':{
  'session_stream_reconnect_missing':'remote.rs stores StreamFailureListener but no call sites invoke it; follow exits after carrier disconnect/end and restart reuses an already-true stop watch.',
  'settings_event_shadowed':'main.rs intercepts settings/document-updated before `$events`; therefore the `$events` branch that refreshes model catalog/plugin invalidation cannot see that event.',
  'models_invalidation_bridge_orphaned':'models_host.rs contains build_models_store/spawn_invalidation_bridge, but main.rs directly calls ModelsSettingsStore::new and NativeModelsHost::new; build_models_store has no candidate hit.',
  'timed_question_claim_missing':'questions.rs has no attachWait/timed hit and reads top-level request["callId"] rather than request.wait.callId.',
 }
}
write(ART/'static-analysis.json',json.dumps(analysis,indent=2)+'\n')

# Binary freshness/static verification (no launch here).
manifest_path=RUNTIME/'build-manifest.json'
fresh={'checked_at':utc(),'manifest_path':str(manifest_path),'runtime_launch':'separate runtime driver'}
try:
    manifest=json.loads(manifest_path.read_text())
    fresh['manifest']=manifest
    fresh['candidate_commit_matches']=manifest.get('candidate_commit')==NEW
    fresh['files']={}
    for key in ('dsh','dsh-gpui'):
        p=RUNTIME/key
        if p.exists():
            h=hashlib.sha256()
            with p.open('rb') as f:
                for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
            st=p.stat(); expect=(manifest.get('files') or {}).get(key) or {}
            fresh['files'][key]={'path':str(p),'sha256':h.hexdigest(),'size':st.st_size,'mtime_epoch':st.st_mtime,'mtime_local':datetime.fromtimestamp(st.st_mtime).isoformat(),'manifest_sha256':expect.get('sha256'),'manifest_size':expect.get('size'),'manifest_mtime':expect.get('mtime'),'sha256_match':h.hexdigest()==expect.get('sha256'),'size_match':st.st_size==expect.get('size')}
        else: fresh['files'][key]={'path':str(p),'missing':True}
except Exception as e: fresh['error']=repr(e)
write(ART/'freshness.json',json.dumps(fresh,indent=2)+'\n')
write(ART/'build-manifest-copy.json',json.dumps(manifest if 'manifest' in locals() else {},indent=2)+'\n')
write(ART/'binary-verification.json',json.dumps({'checked_at':utc(),'files':fresh.get('files',{}),'candidate_commit_matches':fresh.get('candidate_commit_matches')},indent=2)+'\n')

write(ART/'commands.txt',textwrap.dedent(f'''\
# Commands used by this lane (exact forms; Python generation script embeds the same read-only operations)
mkdir -p {ART}
cat /Users/devin/dsh-fleet60-runtime/build-manifest.json
ls -l /Users/devin/dsh-fleet60-runtime/dsh /Users/devin/dsh-fleet60-runtime/dsh-gpui
shasum -a 256 /Users/devin/dsh-fleet60-runtime/dsh /Users/devin/dsh-fleet60-runtime/dsh-gpui
stat -f '%Sm %N' -t '%Y-%m-%dT%H:%M:%S%z' /Users/devin/dsh-fleet60-runtime/dsh /Users/devin/dsh-fleet60-runtime/dsh-gpui
git -C /Users/devin/repos/deepseek-harness-gpui diff --name-status {FLEET58} {NEW}
git -C /Users/devin/repos/deepseek-harness-gpui diff --stat {FLEET58} {NEW}
git -C /Users/devin/repos/deepseek-harness-gpui show {NEW}:<path>   # every candidate excerpt/hash; mutable parent worktree content was not used
python3 {ART/'generate_static.py'}
python3 {ART/'run_runtime_validation.py'}   # serialized through mkdir /tmp/dsh60-runtime-lock; see runtime-summary.json
'''))

print(json.dumps({'generated_at':utc(),'artifact_dir':str(ART),'candidate':NEW,'fleet58_baseline':FLEET58,'oracle_head':oracle_head,'oracle_dirty':oracle_dirty,'blob_rows':rows},indent=2))
