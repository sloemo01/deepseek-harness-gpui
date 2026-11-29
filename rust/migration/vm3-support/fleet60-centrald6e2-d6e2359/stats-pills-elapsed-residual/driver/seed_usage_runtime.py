#!/usr/bin/env python3
"""Create a small isolated runtime home with one cloned recorded v4 session.
The large plugin payload is an APFS clone under /tmp and is deleted after runtime validation.
"""
import json, pathlib, re, subprocess, uuid
from datetime import datetime, timezone

ROOT = pathlib.Path('/tmp/dsh60-stats-pills-usage-runtime')
HOME = ROOT/'home'
WORKSPACE = ROOT/'workspace'
SNAPSHOT = pathlib.Path('/Users/devin/repos/deepseek-harness/snapshots/web/present/session.v4.jsonl')
SESSION_ID = 'session-11111111-2222-4333-8444-555555555555'
WORKSPACE_ID = 'aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee'

def utcnow():
    return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

def workspace_key(path):
    return '--' + str(path).strip('/').replace('/', '-') + '--'

def token_value(token):
    values = {
        'clientTimeZone': 'UTC',
        'cwd': str(WORKSPACE.resolve()),
        'elapsed': '0ms',
        'id:1': 'job-stats-pills-1',
        'rpc:1': 'rpc-stats-pills-1',
        'session:1': SESSION_ID,
        'sourceRoot': str(WORKSPACE.resolve()),
        'system': 'validation system prompt',
        'timeContextTimestamp': '2026-11-08T00:00:00.000Z',
        'tools': '[]',
        'webUrl': 'http://127.0.0.1/',
    }
    if token.startswith('message:'):
        return 'message-' + token.split(':',1)[1]
    return values.get(token, token)

def first_stream_token_time(stream):
    for record in stream:
        if record.get('type') == 'chunk':
            chunk = record.get('chunk', {})
            if chunk.get('type') in {'text-delta','reasoning-delta'} and chunk.get('text'):
                return record.get('time')
            if chunk.get('type') == 'tool-call-delta' and (chunk.get('argumentsDelta') or chunk.get('name') is not None):
                return record.get('time')
        elif record.get('type') == 'tool-call-chunks':
            if record.get('name') is not None:
                return record.get('time0')
    return None

def inject_token_delta(event):
    stream = event.get('data', {}).get('stream')
    if not isinstance(stream, list) or first_stream_token_time(stream) is not None:
        return
    # Both recorded steps begin with reasoning at index 0. One non-empty raw delta is
    # sufficient for the projection's first-token boundary; final content is unchanged.
    for i, record in enumerate(stream):
        if record.get('type') == 'chunk' and record.get('chunk', {}).get('type') == 'block-start':
            chunk = record['chunk']
            if chunk.get('blockType') == 'reasoning':
                stream.insert(i + 1, {'type':'chunk','time':record.get('time',0)+1,'chunk':{'type':'reasoning-delta','index':chunk.get('index',0),'text':'x'}})
                return

def build():
    lines = SNAPSHOT.read_text().splitlines()
    rows = []
    seq = 0
    time_cursor = 1794196384500
    for lineno, line in enumerate(lines, 1):
        obj = json.loads(line)
        if obj.get('type') == 'session':
            obj['id'] = SESSION_ID
            obj['cwd'] = str(WORKSPACE.resolve())
            obj['createdAt'] = 1794196384500
            rows.append(obj)
            continue
        # Normalize every volatile placeholder before validation/playback.
        text = json.dumps(obj, ensure_ascii=False, separators=(',',':'))
        text = re.sub(r'\{\{([^}]+)\}\}', lambda m: token_value(m.group(1)), text)
        obj = json.loads(text)
        if obj.get('type') == 'request/header' and obj.get('data',{}).get('header',{}).get('tools') in ([], '[]'):
            # Current durable validation requires an empty tool list to be omitted.
            del obj['data']['header']['tools']
        if obj.get('type') == 'assistant/message':
            inject_token_delta(obj)
            first = first_stream_token_time(obj['data'].get('stream', []))
            if first is not None:
                time_cursor = max(time_cursor + 5, int(first) + 80)
            else:
                time_cursor += 5
        else:
            time_cursor += 5
        obj['seq'] = seq
        obj['time'] = time_cursor
        seq += 1
        rows.append(obj)
    return ''.join(json.dumps(row, ensure_ascii=False, separators=(',',':')) + '\n' for row in rows)

def main():
    backend = HOME/'profiles/desktop/desktop-backend'
    settings = {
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
    settings_path = backend/'settings.json'
    settings_path.parent.mkdir(parents=True, exist_ok=True)
    settings_path.write_text(json.dumps(settings, indent=2))
    now = utcnow()
    records = backend/'workspace/records'
    records.mkdir(parents=True, exist_ok=True)
    (records/f'{WORKSPACE_ID}.json').write_text(json.dumps({
        'path': str(WORKSPACE.resolve()),
        'title': 'stats-pills-isolated-workspace',
        'sessionIds': [SESSION_ID],
        'createdAt': now,
        'updatedAt': now,
    }, indent=2))
    (backend/'workspace/global.json').write_text(json.dumps({
        'initialized': True,
        'defaultWorkspaceId': WORKSPACE_ID,
        'workspaceIds': [WORKSPACE_ID],
        'archivedSessionIds': [],
        'pinnedSessionIds': [],
    }, indent=2))
    session_dir = backend/'sessions'/workspace_key(WORKSPACE.resolve())/SESSION_ID
    session_dir.mkdir(parents=True, exist_ok=True)
    plain = ROOT/'seeded-session.v4.jsonl'
    plain.write_text(build())
    lines = plain.read_text().splitlines(keepends=True)
    target = session_dir/'session.v4.jsonl.zstd'
    # Physical v4 zstd logs use frame boundaries as framing: frame one is exactly
    # the newline-terminated header, frame two the newline-terminated event batch.
    with target.open('wb') as out:
        subprocess.run(['zstd','-q','-c'], input=lines[0].encode(), stdout=out, check=True)
        if len(lines) > 1:
            subprocess.run(['zstd','-q','-c'], input=''.join(lines[1:]).encode(), stdout=out, check=True)
    artifact_log = pathlib.Path(__file__).resolve().parents[1]/'logs/seeded-session.v4.jsonl'
    artifact_log.parent.mkdir(parents=True, exist_ok=True)
    artifact_log.write_text(plain.read_text())
    plain.unlink()
    selection={'dsh.sessions.current':json.dumps({'sessionId':SESSION_ID},separators=(',',':'))}
    instance=ROOT/'instance'
    instance.mkdir(parents=True,exist_ok=True)
    (instance/'client-local-storage.json').write_text(json.dumps(selection,indent=2))
    print(json.dumps({'session_id': SESSION_ID, 'session_file': str(session_dir/'session.v4.jsonl.zstd'), 'workspace': str(WORKSPACE.resolve())}))
if __name__ == '__main__':
    main()
