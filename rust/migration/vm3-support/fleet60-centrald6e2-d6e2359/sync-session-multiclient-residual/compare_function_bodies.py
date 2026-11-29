#!/usr/bin/env python3
import hashlib,json,subprocess,datetime
REPO='/Users/devin/repos/deepseek-harness-gpui'
OLD='725e33f29b3c3e336fa9aade145c7de68d95701b'
NEW='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/sync-session-multiclient-residual'
def show(rev,path): return subprocess.check_output(['git','-C',REPO,'show',rev+':'+path],text=True)
def extract(text,needle):
    i=text.find(needle)
    if i<0: return ''
    j=text.find('{',i)
    if j<0: return text[i:i+500]
    depth=0; k=j
    in_str=False; esc=False; in_char=False; line_comment=False; block_comment=0
    while k<len(text):
        c=text[k]; n=text[k+1] if k+1<len(text) else ''
        if line_comment:
            if c=='\n': line_comment=False
        elif block_comment:
            if c=='/' and n=='*': block_comment+=1; k+=1
            elif c=='*' and n=='/': block_comment-=1; k+=1
        elif in_str:
            if esc: esc=False
            elif c=='\\': esc=True
            elif c=='"': in_str=False
        elif in_char:
            if esc: esc=False
            elif c=='\\': esc=True
            elif c=="'": in_char=False
        else:
            if c=='/' and n=='/': line_comment=True; k+=1
            elif c=='/' and n=='*': block_comment=1; k+=1
            elif c=='"': in_str=True
            elif c=="'" and n not in 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_': in_char=True
            elif c=='{': depth+=1
            elif c=='}':
                depth-=1
                if depth==0: return text[i:k+1]
        k+=1
    return text[i:]
items=[
('rust/apps/web/src/backend.rs','fn forward_live_session_events'),('rust/apps/web/src/backend.rs','fn observe_live_session'),('rust/apps/web/src/backend.rs','async fn session_rename'),('rust/apps/web/src/backend.rs','async fn session_projections'),('rust/apps/web/src/backend.rs','async fn session_prompt'),('rust/apps/web/src/backend.rs','async fn session_events'),('rust/apps/web/src/backend.rs','async fn session_follow'),('rust/apps/web/src/backend.rs','async fn session_control_stream'),('rust/apps/web/src/backend.rs','fn projection_facade'),('rust/apps/web/src/backend.rs','fn projection_hints_for_session'),
('rust/apps/dsh-gpui/src/main.rs','fn install_session_runtime'),('rust/apps/dsh-gpui/src/main.rs','fn apply_window_update'),
('rust/crates/api/session-controller/src/units/u002/composer.rs','impl PreStepListener for JsPreStepBridgeListener'),
('rust/crates/api/session-controller/src/units/u003/manager.rs','pub fn handle_connected'),('rust/crates/api/session-controller/src/units/u003/manager.rs','fn build_list_snapshot'),('rust/crates/api/session-controller/src/units/u003/projections.rs','pub fn clear'),('rust/crates/session/session-title/src/units/u037c/mod.rs','pub fn rename')]
out=[]
for path,needle in items:
    a=extract(show(OLD,path),needle); b=extract(show(NEW,path),needle)
    row={'path':path,'needle':needle,'same':a==b,'fleet58_present':bool(a),'candidate_present':bool(b),'fleet58_len':len(a),'candidate_len':len(b),'fleet58_sha256':hashlib.sha256(a.encode()).hexdigest(),'candidate_sha256':hashlib.sha256(b.encode()).hexdigest()}
    out.append(row)
meta={'created_at':datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z'),'old':OLD,'new':NEW,'items':out}
open(ART+'/function-body-comparison.json','w').write(json.dumps(meta,indent=2))
print(json.dumps(meta,indent=2))
