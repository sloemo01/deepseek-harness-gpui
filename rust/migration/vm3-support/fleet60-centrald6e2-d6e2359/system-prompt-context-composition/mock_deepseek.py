#!/usr/bin/env python3
import json, sys, time, threading
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

outdir = Path(sys.argv[1]); outdir.mkdir(parents=True, exist_ok=True)
log_path = outdir/'requests.jsonl'
port_path = outdir/'port.txt'
lock = threading.Lock()

def sse(obj):
    return 'data: '+json.dumps(obj,separators=(',',':'))+'\n\n'
RESPONSE = (
    sse({'type':'message_start','message':{'usage':{'input_tokens':1,'output_tokens':1}}})+
    sse({'type':'content_block_start','index':0,'content_block':{'type':'text','text':''}})+
    sse({'type':'content_block_delta','index':0,'delta':{'type':'text_delta','text':'validation-complete'}})+
    sse({'type':'content_block_stop','index':0})+
    sse({'type':'message_delta','delta':{'stop_reason':'end_turn'},'usage':{'input_tokens':1,'output_tokens':1}})+
    sse({'type':'message_stop'})
).encode()
class H(BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(self, fmt, *args):
        pass
    def do_GET(self):
        if self.path.startswith('/models'):
            body=json.dumps({'data':[{'id':'deepseek-flash','object':'model'}]}).encode()
            self.send_response(200); self.send_header('content-type','application/json'); self.send_header('content-length',str(len(body))); self.end_headers(); self.wfile.write(body)
        else:
            body=b'{}'; self.send_response(200); self.send_header('content-type','application/json'); self.send_header('content-length',str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_POST(self):
        if self.headers.get('transfer-encoding','').lower() == 'chunked':
            chunks=[]
            while True:
                line=self.rfile.readline(65536).strip()
                try: size=int(line.split(b';',1)[0],16)
                except Exception: size=0
                if size==0:
                    # consume trailers through the empty line
                    while True:
                        trailer=self.rfile.readline(65536)
                        if trailer in (b'\r\n',b'\n',b''): break
                    break
                chunks.append(self.rfile.read(size)); self.rfile.read(2)
            raw=b''.join(chunks)
        else:
            length=int(self.headers.get('content-length','0') or 0)
            raw=self.rfile.read(length)
        rec={'at':time.time(),'method':'POST','path':self.path,'headers':{k:v for k,v in self.headers.items() if k.lower() not in ('authorization','x-api-key')},'body_length':len(raw),'body_text':raw.decode('utf-8','replace')}
        try:
            rec['body_json']=json.loads(raw)
        except Exception as e:
            rec['json_error']=repr(e)
        with lock:
            with open(log_path,'a') as f: f.write(json.dumps(rec,ensure_ascii=False)+'\n')
        if self.path.endswith('/messages'):
            self.send_response(200); self.send_header('content-type','text/event-stream'); self.send_header('cache-control','no-cache'); self.send_header('content-length',str(len(RESPONSE))); self.end_headers(); self.wfile.write(RESPONSE)
        else:
            body=b'{}'; self.send_response(200); self.send_header('content-type','application/json'); self.send_header('content-length',str(len(body))); self.end_headers(); self.wfile.write(body)
server=HTTPServer(('127.0.0.1',0),H)
port_path.write_text(str(server.server_port))
print(server.server_port, flush=True)
server.serve_forever()
