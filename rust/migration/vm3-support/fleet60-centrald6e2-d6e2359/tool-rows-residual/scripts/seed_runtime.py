#!/usr/bin/env python3
"""Create the isolated fleet60 tool-rows runtime home with one recorded v4 session."""
import json, pathlib, re, subprocess
ROOT = pathlib.Path('/tmp/dsh60-tool-rows-runtime')
HOME = ROOT/'home'
WORKSPACE = pathlib.Path('/private/tmp/dsh60-tool-rows-runtime/workspace')
SNAPSHOT = pathlib.Path('/Users/devin/repos/deepseek-harness/snapshots/web/present/session.v4.jsonl')
SESSION_ID = 'session-51111111-2222-4333-8444-555555555555'

def workspace_key(path): return '--' + str(path).strip('/').replace('/', '-') + '--'
def token_value(token):
    values = {
        'clientTimeZone': 'UTC', 'cwd': str(WORKSPACE), 'elapsed': '0ms', 'id:1': 'job-tool-rows-1',
        'rpc:1': 'rpc-tool-rows-1', 'session:1': SESSION_ID, 'sourceRoot': str(WORKSPACE),
        'system': 'validation system prompt', 'timeContextTimestamp': '2026-11-08T00:00:00.000Z',
        'tools': '[]', 'webUrl': 'http://127.0.0.1/',
    }
    if token.startswith('message:'): return 'message-' + token.split(':',1)[1]
    return values.get(token, token)
def build():
    rows=[]; seq=0; time_cursor=1794196384500
    for line in SNAPSHOT.read_text().splitlines():
        obj=json.loads(line)
        if obj.get('type') == 'session':
            obj['id']=SESSION_ID; obj['cwd']=str(WORKSPACE); obj['createdAt']=time_cursor; rows.append(obj); continue
        text=json.dumps(obj,ensure_ascii=False,separators=(',',':'))
        text=re.sub(r'\{\{([^}]+)\}\}',lambda m: token_value(m.group(1)),text)
        obj=json.loads(text)
        hdr=obj.get('data',{}).get('header',{})
        if obj.get('type') == 'request/header' and 'tools' in hdr:
            t=hdr['tools']
            if isinstance(t,str):
                try: t=json.loads(t)
                except Exception: t=[]
            if not t: del hdr['tools']
            else: hdr['tools']=t
        time_cursor += 5
        obj['seq']=seq; obj['time']=time_cursor; seq += 1; rows.append(obj)
    return ''.join(json.dumps(row,ensure_ascii=False,separators=(',',':'))+'\n' for row in rows)
def main():
    (ROOT/'workspace').mkdir(parents=True,exist_ok=True)
    backend=HOME/'profiles/desktop/desktop-backend'
    settings={
      'ui-settings-general': {'value': {'welcomeNoticeVersion': '2026-09-28.1'}, 'revision': 1},
      'ui-settings-models': {'value': {'credentialOnboarding': False}, 'revision': 0},
      'ui-settings-account': {'value': {'version':1,'step':'welcome','purpose':None,'process':None,'completion':None,'usage':{'transcriptView':'compact','performanceUsage':'detailed'},'developerTools':False}, 'revision':0},
      'ui-chat': {'value': {'transcriptView':None,'collapseTiming':'completion','foldedReplies':'all','performanceUsage':'detailed','linkOpening':'sidebar'}, 'revision':0},
      'ui-conversation': {'value': {'busyEnter':'queue'}, 'revision':0},
      'ui-settings': {'value': {'enabled': True}, 'revision':0},
      'locale': {'value': {'preference': None}, 'revision':0},
      'ui-theme': {'value': {'preference':'system','fontSize':14,'codeFontSize':11,'terminalFontSize':13,'textFontFamily':'','codeFontFamily':'','terminalFontFamily':''}, 'revision':0},
      'permission': {'value': {'defaultPreset': None}, 'revision':0},
      'action-cards': {'value': {'enabled': True}, 'revision':0},
      'session-log-deepseek': {'value': {'enabled': False}, 'revision':0},
      'llm': {'value': {'providers': {}}, 'revision':0},
    }
    sp=backend/'settings.json'; sp.parent.mkdir(parents=True,exist_ok=True); sp.write_text(json.dumps(settings,indent=2))
    session_dir=backend/'sessions'/workspace_key(WORKSPACE)/SESSION_ID
    session_dir.mkdir(parents=True,exist_ok=True)
    plain=ROOT/'seeded-session.v4.jsonl'; plain.write_text(build())
    lines=plain.read_text().splitlines(keepends=True)
    target=session_dir/'session.v4.jsonl.zstd'
    with target.open('wb') as out:
        subprocess.run(['zstd','-q','-c'],input=lines[0].encode(),stdout=out,check=True)
        if len(lines)>1: subprocess.run(['zstd','-q','-c'],input=''.join(lines[1:]).encode(),stdout=out,check=True)
    print(json.dumps({'session_id':SESSION_ID,'session_file':str(target),'workspace':str(WORKSPACE),'events':len(lines)-1}))
if __name__=='__main__': main()
