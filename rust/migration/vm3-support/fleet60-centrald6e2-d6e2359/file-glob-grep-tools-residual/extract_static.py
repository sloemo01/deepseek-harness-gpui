#!/usr/bin/env python3
import subprocess, json
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/file-glob-grep-tools-residual')
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
C='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
P='725e33f29b3c3e336fa9aade145c7de68d95701b'
O='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'

def git(repo,args): return subprocess.check_output(['git','-C',repo]+args, text=True)
def show(repo,commit,path): return subprocess.check_output(['git','-C',repo,'show',f'{commit}:{path}'], text=True)
def blob(repo,commit,path):
    try: return git(repo,['rev-parse',f'{commit}:{path}']).strip()
    except subprocess.CalledProcessError: return None
def excerpt(repo,commit,path,ranges):
    lines=show(repo,commit,path).splitlines(); out=[]
    for a,b in ranges:
        out.append(f'--- {path}:{a}-{b} @ {commit} ---')
        for n in range(a,min(b,len(lines))+1): out.append(f'{n:5d}\t{lines[n-1]}')
    return '\n'.join(out)+'\n'
candidate={
'rust/crates/cordis/src/js_bridge/node_worker.rs':[(1275,1298),(3198,3215),(3968,3997),(5258,5420),(5818,5845),(6532,6546),(6588,6605)],
'rust/crates/core/tools/src/units/u022a/js_mirror.rs':[(50,143),(292,342),(600,632)],
'rust/crates/core/tools/src/units/u022a/mod.rs':[(260,325),(404,442)],
'rust/crates/core/tools/src/units/u022b/pipeline.rs':[(155,180),(198,207),(455,475),(899,924)],
'rust/crates/core/tools/src/units/u022b/batch.rs':[(497,512)],
'rust/crates/api/session-controller/src/units/u002/composer.rs':[(2209,2222),(2256,2263)],
'rust/apps/dsh/src/desktop_remote.rs':[(952,999)],
'rust/crates/boot/app-boot/src/units/u093a/inventory.rs':[(610,628)],
'rust/crates/boot/app-boot/src/units/u093a/mod.rs':[(97,108),(350,370)],
'rust/crates/boot/app-boot/src/units/u093a/agent_plane_bridge.rs':[(1,100),(320,382)],
'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs':[(195,225),(655,668)],
'rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs':[(109,130),(185,245),(380,407),(435,456),(599,709)],
'rust/crates/client/ui-tool/src/units/u127a/render.rs':[(760,915)],
'rust/crates/client/ui-tool/src/units/u127a/cards.rs':[(455,512)],
'rust/crates/session/working-directory/src/units/u030c/service.rs':[(227,255),(290,365),(480,515)],
}
oracle={
'packages/fs/tool-fs-search/src/glob.ts':[(85,105),(180,220),(270,390)],
'packages/fs/tool-fs-search/src/grep.ts':[(130,156),(300,372)],
'packages/fs/tool-fs-search/src/index.ts':[(55,80)],
'packages/fs/tool-fs-search/src/search-core.ts':[(195,260),(340,382)],
'packages/fs/tool-fs-search/src/presentation.ts':[(55,70),(126,170),(190,212)],
'packages/util/ripgrep/src/index.ts':[(1,45)],
'packages/core/tools/src/pipeline.ts':[(100,116),(497,515),(557,588)],
'packages/core/tools/src/batch.ts':[(252,265)],
'packages/core/tool-executor-native/src/index.ts':[(1,40)],
'packages/client/ui-primitives/src/SearchBlock.tsx':[(90,282)],
'packages/experimental/worktree/src/archive.ts':[(80,96)],
'packages/session/working-directory/src/index.ts':[(160,212)],
}
ctext=''; otext=''; hashes={}
for p,r in candidate.items():
    ctext+=excerpt(RUST,C,p,r)+'\n'
    hashes[p]={'candidate_blob':blob(RUST,C,p),'fleet58_blob':blob(RUST,P,p),'unchanged_since_fleet58':blob(RUST,C,p)==blob(RUST,P,p)}
for p,r in oracle.items(): otext+=excerpt(ORACLE,O,p,r)+'\n'
(ART/'candidate-excerpts.txt').write_text(ctext)
(ART/'oracle-excerpts.txt').write_text(otext)
(ART/'source-identity-and-hashes.json').write_text(json.dumps({'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'candidate_commit':C,'fleet58_commit':P,'oracle_commit':O,'candidate_subject':git(RUST,['show','-s','--format=%H %cI %s',C]).strip(),'oracle_subject':git(ORACLE,['show','-s','--format=%H %cI %s',O]).strip(),'files':hashes},indent=2)+'\n')
(ART/'candidate-file-hashes.txt').write_text('\n'.join(f"{v['candidate_blob']}  {k}  fleet58={v['fleet58_blob']} unchanged_since_fleet58={v['unchanged_since_fleet58']}" for k,v in hashes.items())+'\n')
grep_cmds=[
 ['grep','-n','-E','execute_glob|execute_grep',C,'--','rust/crates','rust/apps'],
 ['grep','-n','-E','tool-fs-search|dsh-fs-tool-fs-search',C,'--','rust/crates','rust/apps'],
 ['grep','-n','-E','subprocess|installBridgeProjections|unsupported native service projection',C,'--','rust/crates/cordis/src/js_bridge','rust/crates/core/tools/src/units/u022a'],
 ['grep','-n','-E','presentationMeta|presentation_meta|isConcurrencySafe|presenter|presentCall|presentResult',C,'--','rust/crates/core/tools/src/units/u022a','rust/crates/core/tools/src/units/u022b','rust/crates/cordis/src/js_bridge/node_worker.rs'],
 ['grep','-n','-E','working-directory/access|WorkingDirectoryAccess|on_access',C,'--','rust/crates/experimental','rust/crates/session','rust/crates/core','rust/apps'],
 ['grep','-n','-E','tools/post-execute|spillStore',C,'--','rust/crates/cordis/src/js_bridge','rust/crates/core/tools','rust/apps/dsh/src/desktop_remote.rs'],
]
parts=[]
for args in grep_cmds:
    cp=subprocess.run(['git','-C',RUST]+args,text=True,capture_output=True)
    parts.append('$ git -C '+RUST+' '+' '.join(args)+'\nexit='+str(cp.returncode)+'\n'+cp.stdout+cp.stderr)
(ART/'static-grep-proofs.txt').write_text('\n'.join(parts))
print('static extraction complete',len(candidate),len(oracle))
