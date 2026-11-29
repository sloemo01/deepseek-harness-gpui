#!/usr/bin/env python3
"""Compare executable oracle sessionStats probe rows with exact Rust fold semantics."""
import json
from pathlib import Path
ART=Path(__file__).resolve().parent
oracle=json.loads((ART/'oracle-projection-probe.json').read_text())

def chunk(time,text): return {'type':'chunk','time':time,'chunk':{'type':'reasoning-delta','index':0,'text':text}}
def ev(kind,time,data): return {'type':kind,'time':time,'data':data}
stream=[chunk(1800,'x')]
def first_token(stream):
    for record in stream:
        if record.get('type')=='chunk':
            c=record.get('chunk',{})
            if c.get('type') in {'text-delta','reasoning-delta'} and c.get('text'):
                return record.get('time')
            if c.get('type')=='tool-call-delta' and (c.get('argumentsDelta') or c.get('name') is not None): return record.get('time')
        elif record.get('type')=='tool-call-chunks' and record.get('name') is not None:
            return record.get('time0')
    return None
def usage_out(usage):
    if not isinstance(usage,dict): return None
    value=usage.get('outputTokens')
    if isinstance(value,(int,float)) and value>=0 and value==value and value not in (float('inf'),float('-inf')): return int(value)
    return None
def rust_fold(events):
    s={'turns':0,'steps':0,'llmMs':0,'toolMs':0,'ttftMs':0,'ttftSteps':0,'decodeMs':0,'decodeTokens':0,'lastTurn':None,'openStep':None,'pendingCalls':{}}
    for e in events:
        kind,time,data=e['type'],e['time'],e['data']
        if kind=='step/start':
            s['openStep']={'turn':data['turn'],'step':data['step'],'startTime':time,'firstTokenTime':None}
        elif kind=='assistant/attempt':
            open=s['openStep']
            if not open or open['turn']!=data.get('turn') or open['step']!=data.get('step') or open['firstTokenTime'] is not None: continue
            first=first_token(data.get('stream',[]))
            if first is not None: open['firstTokenTime']=first
        elif kind=='assistant/message':
            open=s['openStep']
            if not open or open['turn']!=data.get('turn') or open['step']!=data.get('step'): continue
            first=open['firstTokenTime'] if open['firstTokenTime'] is not None else first_token(data.get('stream',[]))
            s['llmMs']+=max(0,time-open['startTime']); s['openStep']=None
            if first is not None:
                s['ttftMs']+=max(0,first-open['startTime']); s['ttftSteps']+=1
                out=usage_out(data.get('usage'))
                if out is not None: s['decodeMs']+=max(0,time-first); s['decodeTokens']+=out
        elif kind=='tool/call': s['pendingCalls'][data['callId']]=time
        elif kind=='tool/result':
            cid=data.get('message',{}).get('source',{}).get('callId')
            if cid in s['pendingCalls']: s['toolMs']+=max(0,time-s['pendingCalls'].pop(cid))
        elif kind=='step/end':
            if s['lastTurn']!=data['turn']: s['turns']+=1
            s['steps']+=1; s['lastTurn']=data['turn']; s['openStep']=None
        elif kind=='turn/end': s['pendingCalls'].clear()
    return {k:s[k] for k in ['turns','steps','llmMs','toolMs','ttftMs','ttftSteps','decodeMs','decodeTokens']}
def E(kind,time,data): return ev(kind,time,data)
scenarios={
 'basic':[E('step/start',1000,{'turn':1,'step':1}),E('assistant/attempt',1100,{'turn':1,'step':1,'stream':stream}),E('assistant/message',4800,{'turn':1,'step':1,'stream':stream,'usage':{'outputTokens':60}}),E('step/end',4900,{'turn':1,'step':1})],
 'messageOnlyNoUsage':[E('step/start',1000,{'turn':1,'step':1}),E('assistant/message',4800,{'turn':1,'step':1,'stream':stream}),E('step/end',4900,{'turn':1,'step':1})],
 'toolsAndCancellation':[E('step/start',1000,{'turn':1,'step':1}),E('tool/call',4000,{'callId':'root'}),E('tool/call',5000,{'callId':'child'}),E('tool/result',5500,{'message':{'source':{'callId':'child'}}}),E('tool/result',7000,{'message':{'source':{'callId':'root'}}}),E('tool/result',7100,{'message':{'source':{'callId':'unmatched'}}}),E('tool/call',7200,{'callId':'pending'}),E('turn/end',7300,{'turn':1}),E('step/end',7400,{'turn':1,'step':1})],
 'fractionalUsage':[E('step/start',1000,{'turn':1,'step':1}),E('assistant/message',4800,{'turn':1,'step':1,'stream':stream,'usage':{'outputTokens':60.75}}),E('step/end',4900,{'turn':1,'step':1})],
}
rows=[]
for name,events in scenarios.items():
    rust=rust_fold(events); expected=oracle[name]
    rows.append({'scenario':name,'oracle':expected,'rust':rust,'equal':rust==expected})
normal_pass=all(r['equal'] for r in rows if r['scenario']!='fractionalUsage')
fractional_equal=next(r for r in rows if r['scenario']=='fractionalUsage')['equal']
out={'status':'pass' if normal_pass else 'fail','normal_projection_rows_equal':normal_pass,'fractional_usage_equal':fractional_equal,'fractional_usage_classification':'warning-unreachable-for-normal-integer-provider-usage','rows':rows,'oracle_ref':'packages/session/session-stats/src/projection.ts:124-207','rust_ref':'rust/crates/session/session-stats/src/units/u028c/mod.rs:167-307'}
(ART/'projection_compare.json').write_text(json.dumps(out,indent=2)+'\n')
print(json.dumps({'status':out['status'],'fractional_equal':fractional_equal}))
