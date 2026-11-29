#!/usr/bin/env python3
import json, time, sys, re
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
PORT=49377
LOG=sys.argv[1] if len(sys.argv)>1 else '/tmp/dsh48-stop-mock-openai.log'
def log(msg):
    with open(LOG,'a') as f: f.write(time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())+' '+msg+'\n')
def numbered(start,count):
    return ''.join(f'{i}\n' for i in range(start,start+count))
def scenario(body):
    text=json.dumps(body.get('messages',[]))
    if 'ESCAPETEST CONTROL' in text:
        return ['Queued turn starts after cancellation.\n\n'], ''.join(c+'\n' for c in 'ABCDEFGHIJKLMNOPQRSTUVWXYZ')
    if 'ESCAPETEST PRIMARY' in text:
        # Long reasoning then a very long numbered body. The validation click
        # intentionally cancels before completion; the broken pipe is expected.
        reasoning=['Primary cancellation fixture is reasoning while the user queues a second message.\n\n','The stream must remain active long enough for a real Stop click.\n\n']
        return reasoning, numbered(1,1000)
    return ['Auxiliary model call.\n\n'],'ok\n'
def chunk(delta,finish=None,usage=False):
    obj={'id':'mock-stop-response','object':'chat.completion.chunk','created':1760000000,'model':'mock-stream-v1','choices':[{'index':0,'delta':delta,'finish_reason':finish}]}
    if usage: obj['usage']={'prompt_tokens':20,'completion_tokens':900,'total_tokens':920}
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
        n=int(self.headers.get('content-length','0')); raw=self.rfile.read(n)
        try: body=json.loads(raw or b'{}')
        except Exception: body={}
        reasoning,content=scenario(body)
        kind='primary' if 'ESCAPETEST PRIMARY' in json.dumps(body.get('messages',[])) else 'queued' if 'ESCAPETEST CONTROL' in json.dumps(body.get('messages',[])) else 'auxiliary'
        log('request start kind=%s path=%s model=%s content_chars=%d'%(kind,self.path,body.get('model'),len(content)))
        self.send_response(200); self.send_header('content-type','text/event-stream; charset=utf-8'); self.send_header('cache-control','no-cache'); self.end_headers()
        try:
            self.wfile.write(chunk({'role':'assistant'}).encode()); self.wfile.flush()
            for block in reasoning:
                for piece in re.findall(r'.{1,18}',block,flags=re.S):
                    self.wfile.write(chunk({'reasoning_content':piece}).encode()); self.wfile.flush(); time.sleep(.18)
            for line in content.splitlines(True):
                self.wfile.write(chunk({'content':line}).encode()); self.wfile.flush(); time.sleep(.025)
            self.wfile.write(chunk({},'stop',True).encode()); self.wfile.flush(); self.wfile.write(b'data: [DONE]\n\n'); self.wfile.flush()
            log('request complete kind=%s'%kind)
        except (BrokenPipeError,ConnectionResetError):
            log('client closed kind=%s'%kind)
        self.close_connection=True
if __name__=='__main__':
    log('server start port=%d'%PORT)
    ThreadingHTTPServer(('127.0.0.1',PORT),Handler).serve_forever()
