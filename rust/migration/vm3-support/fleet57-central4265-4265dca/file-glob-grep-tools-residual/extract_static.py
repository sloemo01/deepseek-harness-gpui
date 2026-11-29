#!/usr/bin/env python3
import subprocess, json, hashlib
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/file-glob-grep-tools-residual')
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
C='4265dcaee0524760e053106a80a1dab890e3831f'
P='71192adb8480ad4c6102f808a241edc620829e61'
O='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'

def git(repo,args):
    return subprocess.check_output(['git','-C',repo]+args, text=True)

def show(repo,commit,path):
    return subprocess.check_output(['git','-C',repo,'show',f'{commit}:{path}'], text=True)

def blob(repo,commit,path):
    try: return git(repo,['rev-parse',f'{commit}:{path}']).strip()
    except subprocess.CalledProcessError: return None

def excerpt(repo,commit,path,ranges):
    lines=show(repo,commit,path).splitlines()
    out=[]
    for a,b in ranges:
        out.append(f'--- {path}:{a}-{b} @ {commit} ---')
        for n in range(a,min(b,len(lines))+1): out.append(f'{n:5d}\t{lines[n-1]}')
    return '\n'.join(out)+'\n'

candidate={
'rust/crates/cordis/src/js_bridge/node_worker.rs':[(2355,2405),(3125,3148),(3895,3935),(5125,5255)],
'rust/crates/core/tools/src/units/u022a/js_mirror.rs':[(45,135),(285,320)],
'rust/crates/core/tools/src/units/u022a/mod.rs':[(410,440)],
'rust/crates/core/tools/src/units/u022b/pipeline.rs':[(155,180),(455,475),(900,925)],
'rust/crates/core/tool-executor-native/src/units/u024a/mod.rs':[(35,60)],
'rust/apps/dsh/src/desktop_remote.rs':[(895,955)],
'rust/crates/boot/app-boot/src/units/u093a/inventory.rs':[(615,630)],
'rust/crates/boot/app-boot/src/units/u093a/mod.rs':[(85,112)],
'rust/crates/boot/app-boot/src/units/u093a/agent_plane_bridge.rs':[(35,78),(320,382)],
'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs':[(195,225),(655,668)],
'rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs':[(112,130),(185,245),(380,407),(595,705)],
'rust/crates/client/ui-tool/src/units/u127a/render.rs':[(760,915)],
'rust/crates/client/ui-tool/src/units/u127a/cards.rs':[(455,512)],
'rust/crates/session/working-directory/src/units/u030c/service.rs':[(220,255),(290,365),(480,515)],
}
oracle={
'packages/fs/tool-fs-search/src/glob.ts':[(85,105),(180,220),(330,388)],
'packages/fs/tool-fs-search/src/grep.ts':[(130,156),(315,372)],
'packages/fs/tool-fs-search/src/index.ts':[(60,75)],
'packages/fs/tool-fs-search/src/search-core.ts':[(195,260)],
'packages/util/ripgrep/src/index.ts':[(1,45)],
'packages/core/tools/src/pipeline.ts':[(500,515),(550,592)],
'packages/core/tool-executor-native/src/index.ts':[(1,40)],
'packages/client/ui-primitives/src/SearchBlock.tsx':[(90,282)],
'packages/experimental/worktree/src/archive.ts':[(80,96)],
'packages/session/working-directory/src/index.ts':[(160,212)],
}
ctext=''; otext=''; hashes={}
for p,r in candidate.items():
    ctext+=excerpt(RUST,C,p,r)+'\n'
    hashes[p]={'candidate_blob':blob(RUST,C,p),'fleet56_blob':blob(RUST,P,p),'unchanged_since_fleet56':blob(RUST,C,p)==blob(RUST,P,p)}
for p,r in oracle.items():
    otext+=excerpt(ORACLE,O,p,r)+'\n'
(ART/'candidate-excerpts.txt').write_text(ctext)
(ART/'oracle-excerpts.txt').write_text(otext)
(ART/'source-identity-and-hashes.json').write_text(json.dumps({'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'candidate_commit':C,'fleet56_commit':P,'oracle_commit':O,'candidate_subject':git(RUST,['show','-s','--format=%H %cI %s',C]).strip(),'oracle_subject':git(ORACLE,['show','-s','--format=%H %cI %s',O]).strip(),'files':hashes},indent=2)+'\n')
(ART/'candidate-file-hashes.txt').write_text('\n'.join(f"{v['candidate_blob']}  {k}  fleet56={v['fleet56_blob']} unchanged={v['unchanged_since_fleet56']}" for k,v in hashes.items())+'\n')
# exact targeted grep evidence, no shell pipe needed
grep_cmds=[
 ['grep','-n','-E','execute_glob|execute_grep',C,'--','rust/crates','rust/apps'],
 ['grep','-n','-E','tool-fs-search|dsh-fs-tool-fs-search',C,'--','rust/crates','rust/apps'],
 ['grep','-n','-E','subprocess|installBridgeProjections|unsupported native service projection',C,'--','rust/crates/cordis/src/js_bridge','rust/crates/core/tools/src/units/u022a'],
 ['grep','-n','-E','presentationMeta|presentation_meta|isConcurrencySafe|presenter',C,'--','rust/crates/core/tools/src/units/u022a','rust/crates/core/tools/src/units/u022b','rust/crates/cordis/src/js_bridge/node_worker.rs'],
 ['grep','-n','-E','working-directory/access|WorkingDirectoryAccess|access_waterfall',C,'--','rust/crates','rust/apps'],
]
parts=[]
for args in grep_cmds:
    cp=subprocess.run(['git','-C',RUST]+args,text=True,capture_output=True)
    parts.append('$ git -C '+RUST+' '+' '.join(args)+'\nexit='+str(cp.returncode)+'\n'+cp.stdout+cp.stderr)
(ART/'static-grep-proofs.txt').write_text('\n'.join(parts))
print('static extraction complete',len(candidate),len(oracle))
