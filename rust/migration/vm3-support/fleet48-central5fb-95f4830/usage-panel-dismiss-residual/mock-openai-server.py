#!/usr/bin/env python3
"""Lane-local deterministic OpenAI-compatible mock on port 49345."""
import json, time, sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
PORT=49345
LOG=sys.argv[1] if len(sys.argv)>1 else '/tmp/usage-panel-mock.log'
def log(msg):
    with open(LOG,'a') as f: f.write(time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())+' '+msg+'\n')
def chunk(delta,finish=None,usage=False):
    obj={'id':'usage-panel-mock-response','object':'chat.completion.chunk','created':1760000000,'model':'mock-stream-v1','choices':[{'index':0,'delta':delta,'finish_reason':finish}]}
    if usage: obj['usage']={'prompt_tokens':123,'completion_tokens':45,'total_tokens':168}
    return 'data: '+json.dumps(obj,separators=(',',':'))+'\n\n'
class Handler(BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(self,fmt,*args): pass
    def do_GET(self):
        if self.path.endswith('/models'):
            payload=json.dumps({'data':[{'id':'mock-stream-v1','object':'model'}]}).encode()
            self.send_response(200); self.send_header('content-type','application/json'); self.send_header('content-length',str(len(payload))); self.end_headers(); self.wfile.write(payload)
        else:
            self.send_response(404); self.send_header('content-length','0'); self.end_headers()
    def do_POST(self):
        if not self.path.endswith('/chat/completions'):
            self.send_response(404); self.send_header('content-length','0'); self.end_headers(); return
        raw=self.rfile.read(int(self.headers.get('content-length','0')))
        try: body=json.loads(raw or b'{}')
        except Exception: body={}
        text=json.dumps(body.get('messages',[]))
        if 'SECOND_USAGE_PANEL_TURN' in text: answer='Second usage panel fixture complete.'
        else: answer='First usage panel fixture complete.'
        log('request model=%s answer=%r'%(body.get('model'),answer))
        self.send_response(200); self.send_header('content-type','text/event-stream; charset=utf-8'); self.send_header('cache-control','no-cache'); self.end_headers()
        try:
            for data in [chunk({'role':'assistant'}),chunk({'content':answer}),chunk({},'stop',True)]:
                self.wfile.write(data.encode()); self.wfile.flush(); time.sleep(.08)
            self.wfile.write(b'data: [DONE]\n\n'); self.wfile.flush(); log('request complete')
        except (BrokenPipeError,ConnectionResetError): log('client closed')
        self.close_connection=True
if __name__=='__main__':
    log('server start port=%d'%PORT); ThreadingHTTPServer(('127.0.0.1',PORT),Handler).serve_forever()
