#!/usr/bin/env python3
"""Generate exact-candidate static synchronization evidence for fleet56 lane.
Reads Rust only through `git show <candidate>:path`; never uses the mutable parent checkout content."""
import hashlib, json, os, subprocess, textwrap
from datetime import datetime, timezone
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/sync-terminal-settings-residual')
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE=Path('/Users/devin/repos/deepseek-harness')
OLD='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
NEW='71192adb8480ad4c6102f808a241edc620829e61'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def sh(args,cwd=None):
    return subprocess.check_output(args,cwd=cwd,text=True,stderr=subprocess.DEVNULL)
def gitshow(commit,path):
    return subprocess.check_output(['git','-C',RUST,'show',f'{commit}:{path}'])
def sha(b): return hashlib.sha256(b).hexdigest()
def write(path,text):
    path.parent.mkdir(parents=True,exist_ok=True); path.write_text(text)

def excerpt_rust(name,path,ranges,commit=NEW,label=None):
    data=gitshow(commit,path).decode().splitlines()
    out=[f'# exact candidate {commit}:{path}' if label is None else f'# {label} {commit}:{path}']
    for a,b in ranges:
        out.append(f'\n# lines {a}-{b}')
        for i in range(a,min(b,len(data))+1): out.append(f'{i:6d}\t{data[i-1]}')
    write(ART/'excerpts'/name,'\n'.join(out)+'\n')

def excerpt_oracle(name,path,ranges):
    p=ORACLE/path
    data=p.read_text().splitlines()
    out=[f'# oracle /Users/devin/repos/deepseek-harness/{path}',f'# oracle worktree HEAD {oracle_head}']
    for a,b in ranges:
        out.append(f'\n# lines {a}-{b}')
        for i in range(a,min(b,len(data))+1): out.append(f'{i:6d}\t{data[i-1]}')
    write(ART/'excerpts'/name,'\n'.join(out)+'\n')

oracle_head=sh(['git','rev-parse','HEAD'],cwd=ORACLE).strip()
oracle_dirty=bool(sh(['git','status','--porcelain=v1'],cwd=ORACLE).strip())
candidate_object=sh(['git','-C',RUST,'rev-parse',NEW]).strip()
fleet55_object=sh(['git','-C',RUST,'rev-parse',OLD]).strip()
write(ART/'candidate-commit.txt',NEW+'\n')
write(ART/'oracle-revision.txt',json.dumps({'head':oracle_head,'dirty':oracle_dirty},indent=2)+'\n')

# Exact candidate excerpts. Unchanged files carry the same content as fleet55, but these are freshly extracted at 71192adb.
excerpt_rust('rust-remote-session-event-stream.txt','rust/apps/dsh-gpui/src/remote.rs',[(681,705),(749,865),(868,936),(948,956)])
excerpt_rust('rust-session-control-rebaseline.txt','rust/crates/api/session-controller/src/units/u003/session.rs',[(672,710),(980,1005),(1081,1118),(1308,1315),(1680,1699)])
excerpt_rust('rust-session-manager-connected.txt','rust/crates/api/session-controller/src/units/u003/manager.rs',[(879,907)])
excerpt_rust('rust-assistant-stream-fold.txt','rust/crates/api/session-controller/src/units/u003/assistant_stream.rs',[(121,205)])
excerpt_rust('rust-assistant-wire-revisions.txt','rust/crates/api/session-controller/src/units/u003/wire.rs',[(885,938)])
excerpt_rust('rust-main-host-event-listener.txt','rust/apps/dsh-gpui/src/main.rs',[(3330,3480),(6817,6897),(7080,7150),(7254,7269)])
excerpt_rust('rust-select-model-wire-contract.txt','rust/crates/client/ui-model-selection/src/units/u142b/mod.rs',[(681,707),(2114,2131)])
excerpt_rust('rust-questions-waterfall.txt','rust/apps/dsh-gpui/src/questions.rs',[(46,128)])
excerpt_rust('rust-models-settings-loading.txt','rust/apps/dsh-gpui/src/models_settings.rs',[(2434,2565),(2788,2812)])
excerpt_rust('rust-main-models-loading.txt','rust/apps/dsh-gpui/src/main.rs',[(8863,8882)])
excerpt_rust('rust-terminal-create-close-dispose.txt','rust/crates/api/terminal-controller/src/units/u004c/model.rs',[(692,766)])
excerpt_rust('rust-terminal-attachment-detach-drop.txt','rust/crates/api/terminal-controller/src/units/u004b/terminal.rs',[(221,271),(787,849)])
excerpt_rust('rust-remote-event-downlink-parser.txt','rust/crates/client/ui-core/src/interaction.rs',[(49,132)])
excerpt_rust('rust-web-client-approval-question-comparison.txt','rust/crates/client/web/src/browser_app.rs',[(3348,3408),(3410,3440),(3531,3560)])

# Oracle excerpts from the TypeScript/React oracle worktree, with exact current line numbers.
excerpt_oracle('oracle-remote-stream-reconnect.txt',Path('packages/api/gateway/src/client/remote-stream.ts'),[(1,170)])
excerpt_oracle('oracle-journal-stream-restart-dispose-repair.txt',Path('packages/api/gateway/src/client/journal-stream.ts'),[(214,450),(541,565)])
excerpt_oracle('oracle-session-transport-revision-buffer.txt',Path('packages/api/session-controller/src/client/transport.ts'),[(190,285)])
excerpt_oracle('oracle-remote-events-waterfall-result.txt',Path('packages/api/gateway/src/client/remote-events.ts'),[(72,125),(130,260)])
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

# Byte-level mechanical comparison of implicated Rust blobs fleet55 -> candidate.
implicated=[
'rust/apps/dsh-gpui/src/remote.rs','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/src/questions.rs','rust/apps/dsh-gpui/src/models_settings.rs',
'rust/crates/api/session-controller/src/units/u003/session.rs','rust/crates/api/session-controller/src/units/u003/manager.rs','rust/crates/api/session-controller/src/units/u003/assistant_stream.rs','rust/crates/api/session-controller/src/units/u003/wire.rs',
'rust/crates/api/terminal-controller/src/units/u004c/model.rs','rust/crates/api/terminal-controller/src/units/u004b/terminal.rs','rust/crates/client/ui-core/src/interaction.rs','rust/crates/client/ui-model-selection/src/units/u142b/mod.rs','rust/crates/client/web/src/browser_app.rs']
rows=[]
for f in implicated:
    try: oldb=gitshow(OLD,f)
    except subprocess.CalledProcessError: oldb=None
    try: newb=gitshow(NEW,f)
    except subprocess.CalledProcessError: newb=None
    rows.append({'path':f,'fleet55_sha256':sha(oldb) if oldb is not None else None,'candidate_sha256':sha(newb) if newb is not None else None,'byte_identical':oldb==newb,'candidate_bytes':len(newb) if newb is not None else None})
write(ART/'source-object-hashes.json',json.dumps({'fleet55_commit':OLD,'candidate_commit':NEW,'rows':rows},indent=2)+'\n')
with open(ART/'blob-comparison-fleet55-to-candidate.txt','w') as fh:
    for r in rows: fh.write(f"{'SAME' if r['byte_identical'] else 'DIFF'} {r['path']} fleet55={r['fleet55_sha256'][:16] if r['fleet55_sha256'] else 'missing'} candidate={r['candidate_sha256'][:16] if r['candidate_sha256'] else 'missing'} bytes={r['candidate_bytes']}\n")

# Complete diffs for lane-implicated files that did change, plus diff stat. Small enough for artifacts.
for spec,outname in [
    (['git','-C',RUST,'diff','--stat',OLD,NEW,'--','rust/apps/dsh-gpui/src','rust/crates/api/session-controller/src','rust/crates/api/terminal-controller/src','rust/crates/client/ui-core/src','rust/crates/client/ui-model-selection/src'],'diffstat-fleet55-to-candidate-implicated.txt'),
    (['git','-C',RUST,'diff','--unified=8',OLD,NEW,'--','rust/apps/dsh-gpui/src/main.rs'],'diff-fleet55-to-candidate-main.txt'),
    (['git','-C',RUST,'diff','--unified=8',OLD,NEW,'--','rust/crates/client/ui-core/src/chat/browser_transcript.rs','rust/crates/api/session-controller/src/units/u002/composer.rs','rust/crates/client/ui-user-questions/src/units/u123c/contract.rs'],'diff-fleet55-to-candidate-adjacent-sync.txt'),
]:
    try: txt=subprocess.check_output(spec,text=True,stderr=subprocess.STDOUT)
    except subprocess.CalledProcessError as e: txt=e.output
    write(ART/outname,txt)

# Exact positive/negative grep evidence at the candidate. These terms were chosen from oracle-owned generation/revision/dispatch behavior.
grep_specs=[]
def grep_file(path,terms):
    lines=gitshow(NEW,path).decode().splitlines()
    out={}
    for term in terms:
        hits=[{'line':i,'text':line.strip()} for i,line in enumerate(lines,1) if term in line]
        out[term]=hits
    return out
grep_specs.append({'path':'rust/apps/dsh-gpui/src/remote.rs','terms':grep_file('rust/apps/dsh-gpui/src/remote.rs',['failed','restart','buffer_older','session/follow carrier disconnected','task.abort','subscribe()'])})
grep_specs.append({'path':'rust/crates/api/session-controller/src/units/u003/assistant_stream.rs','terms':grep_file('rust/crates/api/session-controller/src/units/u003/assistant_stream.rs',['revision','expected'])})
grep_specs.append({'path':'rust/apps/dsh-gpui/src/main.rs','terms':grep_file('rust/apps/dsh-gpui/src/main.rs',['resetConnected','resetGeneration','reasoningEffort','settings/document-updated','connection/reset','refresh_model_catalog','request_settings_describe'])})
grep_specs.append({'path':'rust/apps/dsh-gpui/src/questions.rs','terms':grep_file('rust/apps/dsh-gpui/src/questions.rs',['attachWait','attach_wait','timed','callId','approval/request','user-questions/request','$events/result'])})
grep_specs.append({'path':'rust/apps/dsh-gpui/src/models_settings.rs','terms':grep_file('rust/apps/dsh-gpui/src/models_settings.rs',['settings/document-updated','credentials/record-updated','credentials/reference-updated','llm/adapters-updated','connection/reset','ensure_loaded'])})
with open(ART/'negative-positive-grep-evidence.txt','w') as fh:
    for block in grep_specs:
        fh.write(f"## {block['path']}\n")
        for term,hits in block['terms'].items():
            fh.write(f"TERM {term!r}: {len(hits)} hit(s)\n")
            for hit in hits[:30]: fh.write(f"  {hit['line']}: {hit['text']}\n")
        fh.write('\n')
write(ART/'grep-evidence.json',json.dumps({'candidate_commit':NEW,'blocks':grep_specs},indent=2)+'\n')

# Binary freshness/static verification (no launch in this script).
manifest_path=Path('/Users/devin/dsh-fleet56-runtime/build-manifest.json')
fresh={'checked_at':utc(),'manifest_path':str(manifest_path),'runtime_launch':'not attempted by static generator'}
try:
    manifest=json.loads(manifest_path.read_text())
    fresh['manifest']=manifest
    fresh['candidate_commit_matches']=manifest.get('candidate_commit')==NEW
    fresh['files']={}
    for key in ('dsh','dsh-gpui'):
        p=Path('/Users/devin/dsh-fleet56-runtime')/key
        if p.exists():
            h=hashlib.sha256()
            with p.open('rb') as f:
                for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
            st=p.stat()
            expect=(manifest.get('files') or {}).get(key) or {}
            fresh['files'][key]={'path':str(p),'sha256':h.hexdigest(),'size':st.st_size,'mtime_epoch':st.st_mtime,'manifest_sha256':expect.get('sha256'),'manifest_size':expect.get('size'),'manifest_mtime':expect.get('mtime'),'manifest_match':h.hexdigest()==expect.get('sha256') and st.st_size==expect.get('size')}
        else: fresh['files'][key]={'path':str(p),'missing':True}
except Exception as e: fresh['error']=repr(e)
write(ART/'freshness.json',json.dumps(fresh,indent=2)+'\n')

# Commands audit.
write(ART/'commands.txt',textwrap.dedent(f'''\
# Commands used by this lane (exact forms; Python generation script embeds the same operations)
mkdir -p {ART}
cat /Users/devin/dsh-fleet56-runtime/build-manifest.json
ls -l /Users/devin/dsh-fleet56-runtime/dsh /Users/devin/dsh-fleet56-runtime/dsh-gpui
shasum -a 256 /Users/devin/dsh-fleet56-runtime/dsh /Users/devin/dsh-fleet56-runtime/dsh-gpui
stat -f '%N %Sm %z' /Users/devin/dsh-fleet56-runtime/dsh /Users/devin/dsh-fleet56-runtime/dsh-gpui
git -C /Users/devin/repos/deepseek-harness-gpui diff --stat {OLD} {NEW} -- rust/apps/dsh-gpui/src rust/crates/api/session-controller/src rust/crates/api/terminal-controller/src rust/crates/client/ui-core/src rust/crates/client/ui-model-selection/src
git -C /Users/devin/repos/deepseek-harness-gpui diff --unified=8 {OLD} {NEW} -- rust/apps/dsh-gpui/src/main.rs
git -C /Users/devin/repos/deepseek-harness-gpui show {NEW}:<path>   # every candidate excerpt/hash; no mutable parent working-tree content used
python3 {ART/'generate_static.py'}
# Runtime lock probe: mkdir /tmp/dsh56-runtime-lock (occupied by another fleet56 lane at probe time; never stolen)
'''))

print(json.dumps({'generated_at':utc(),'artifact_dir':str(ART),'candidate':NEW,'oracle_head':oracle_head,'oracle_dirty':oracle_dirty,'blob_rows':rows},indent=2))
