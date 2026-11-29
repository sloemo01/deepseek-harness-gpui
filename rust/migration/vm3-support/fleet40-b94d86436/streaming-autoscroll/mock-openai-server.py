#!/usr/bin/env python3
import json, time, sys, re
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = 49241
LOG = sys.argv[1] if len(sys.argv) > 1 else '/tmp/mock-openai.log'

def log(msg):
    with open(LOG, 'a') as f:
        f.write(time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()) + ' ' + msg + '\n')

def lines_response(start, count, words):
    return ''.join(f'{i}. ' + ' '.join(f'{w}{i}' for w in words) + '\n' for i in range(start, start + count))

def scenario(body):
    text = json.dumps(body.get('messages', []))
    if 'STREAMING_AUTOSCROLL_SECOND' in text:
        reasoning = [
            'Second response needs a fresh assistant context while the first answer stays durable above it in the transcript.\n\n',
            'The first answer must remain above it without duplication or replacement during the second stream.\n\n',
            'Now continue the numbered evidence with stable line oriented output for visual inspection.\n\n',
        ]
        content = lines_response(141, 72, ['second', 'stream', 'tail', 'evidence', 'row', 'plain', 'text'])
        return reasoning, content
    if 'STREAMING_AUTOSCROLL_FIRST' in text:
        reasoning = [
            'Need answer with many numbered lines while the transcript remains bottom owned at stream start.\n\n',
            'The reader may scroll away while this reasoning streams and the oracle must preserve that position.\n\n',
            'The text block should begin after a visible reasoning to assistant row transition soon afterward.\n\n',
            'Now produce stable line oriented evidence that makes autoscroll ownership easy to inspect.\n\n',
        ]
        content = lines_response(1, 116, ['first', 'stream', 'scroll', 'anchor', 'evidence', 'plain', 'text'])
        return reasoning, content
    return ['Auxiliary model call.\n\n'], 'ok\n'

def chunk(delta, finish=None, usage=False):
    obj = {
        'id': 'mock-stream-response', 'object': 'chat.completion.chunk', 'created': 1760000000,
        'model': 'mock-stream-v1',
        'choices': [{'index': 0, 'delta': delta, 'finish_reason': finish}],
    }
    if usage:
        obj['usage'] = {'prompt_tokens': 20, 'completion_tokens': 900, 'total_tokens': 920}
    return 'data: ' + json.dumps(obj, separators=(',', ':')) + '\n\n'

class Handler(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'
    def log_message(self, fmt, *args): pass
    def do_GET(self):
        if self.path.endswith('/models'):
            payload = json.dumps({'data': [{'id': 'mock-stream-v1', 'object': 'model'}]}).encode()
            self.send_response(200); self.send_header('content-type','application/json'); self.send_header('content-length',str(len(payload))); self.end_headers(); self.wfile.write(payload)
        else:
            self.send_response(404); self.send_header('content-length','0'); self.end_headers()
    def do_POST(self):
        if not self.path.endswith('/chat/completions'):
            self.send_response(404); self.send_header('content-length','0'); self.end_headers(); return
        n = int(self.headers.get('content-length','0'))
        raw = self.rfile.read(n)
        try: body = json.loads(raw or b'{}')
        except Exception: body = {}
        reasoning, content = scenario(body)
        log('request path=%s model=%s reasoning_chars=%d content_chars=%d' % (self.path, body.get('model'), sum(map(len,reasoning)), len(content)))
        self.send_response(200)
        self.send_header('content-type', 'text/event-stream; charset=utf-8')
        self.send_header('cache-control', 'no-cache')
        self.end_headers()
        try:
            self.wfile.write(chunk({'role':'assistant'}).encode()); self.wfile.flush()
            for block in reasoning:
                for piece in re.findall(r'.{1,18}', block, flags=re.S):
                    self.wfile.write(chunk({'reasoning_content': piece}).encode()); self.wfile.flush(); time.sleep(0.35)
            for line in content.splitlines(True):
                for piece in re.findall(r'.{1,16}', line, flags=re.S):
                    self.wfile.write(chunk({'content': piece}).encode()); self.wfile.flush(); time.sleep(0.05)
            self.wfile.write(chunk({}, 'stop', True).encode()); self.wfile.flush()
            self.wfile.write(b'data: [DONE]\n\n'); self.wfile.flush()
            log('request complete path=%s' % self.path)
        except (BrokenPipeError, ConnectionResetError):
            log('client closed path=%s' % self.path)
        self.close_connection = True

if __name__ == '__main__':
    log('server start port=%d' % PORT)
    ThreadingHTTPServer(('127.0.0.1', PORT), Handler).serve_forever()
