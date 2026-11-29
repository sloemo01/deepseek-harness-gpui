#!/usr/bin/env python3
import json, socket, threading, sys, os
from http.server import BaseHTTPRequestHandler, HTTPServer
from socketserver import ThreadingMixIn

out_path=sys.argv[1]
port_path=sys.argv[2]
state={'count':0,'requests':[]}
lock=threading.Lock()

def sse(events):
    return ''.join('data: '+json.dumps(e,separators=(',',':'))+'\n\n' for e in events).encode()

def usage(inp=1,out=1):
    return {'input_tokens':inp,'output_tokens':out}

def message_events(blocks, stop_reason):
    events=[{'type':'message_start','message':{'id':'msg_fake','type':'message','role':'assistant','model':'fake','content':[],'usage':usage(10,1)}}]
    for i,b in enumerate(blocks):
        events.append({'type':'content_block_start','index':i,'content_block':b})
        if b.get('type')=='tool_use' and not b.get('input'):
            events.append({'type':'content_block_delta','index':i,'delta':{'type':'input_json_delta','partial_json':'{}'}})
        events.append({'type':'content_block_stop','index':i})
    events.append({'type':'message_delta','delta':{'stop_reason':stop_reason},'usage':usage(0,2)})
    events.append({'type':'message_stop'})
    return events

def response_for(count, body):
    if count==1:
        return message_events([{'type':'tool_use','id':'call-glob-1','name':'glob','input':{'pattern':'*.txt'}}], 'tool_use')
    if count==2:
        return message_events([{'type':'tool_use','id':'call-grep-1','name':'grep','input':{'pattern':'needle','include':'*.txt'}}], 'tool_use')
    return message_events([{'type':'text','text':'runtime probe complete'}], 'end_turn')

class Handler(BaseHTTPRequestHandler):
    def log_message(self,*args): pass
    def do_POST(self):
        length=int(self.headers.get('content-length','0'))
        raw=self.rfile.read(length)
        if self.path != '/v1/messages':
            self.send_response(404); self.end_headers(); return
        try: body=json.loads(raw)
        except Exception: body={'malformed':raw.decode('utf8','replace')}
        with lock:
            state['count']+=1
            count=state['count']
            # Keep only compact proof, never the large tool schema/system prompt body.
            compact={'count':count,'model':body.get('model'),'tool_count':len(body.get('tools') or []),'message_count':len(body.get('messages') or []),'tool_names':[t.get('name') for t in (body.get('tools') or []) if t.get('name') in ('glob','grep')]}
            tool_results=[]
            for m in body.get('messages') or []:
                for b in m.get('content') or []:
                    if isinstance(b,dict) and b.get('type')=='tool_result':
                        text=''.join(x.get('text','') for x in b.get('content') or [] if isinstance(x,dict))
                        tool_results.append({'tool_use_id':b.get('tool_use_id'),'is_error':b.get('is_error'), 'text_prefix':text[:500]})
            compact['tool_results']=tool_results
            state['requests'].append(compact)
            with open(out_path,'w') as f: json.dump(state,f,indent=2)
        events=response_for(count,body)
        payload=sse(events)
        self.send_response(200)
        self.send_header('content-type','text/event-stream')
        self.send_header('cache-control','no-cache')
        self.send_header('content-length',str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

class Server(ThreadingMixIn,HTTPServer): daemon_threads=True
srv=Server(('127.0.0.1',0),Handler)
with open(port_path,'w') as f: f.write(str(srv.server_port))
print(srv.server_port,flush=True)
srv.serve_forever()
