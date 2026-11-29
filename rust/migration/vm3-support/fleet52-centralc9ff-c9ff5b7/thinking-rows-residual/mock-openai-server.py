#!/usr/bin/env python3
"""Deterministic lane-local OpenAI-compatible stream for thinking/running-row validation."""
import json, time, sys, re
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = 49552
LOG = sys.argv[1] if len(sys.argv) > 1 else '/tmp/dsh52-thinking-rows-mock.log'

def log(msg):
    with open(LOG, 'a') as f:
        f.write(time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()) + ' ' + msg + '\n')

def scenario(body):
    text = json.dumps(body.get('messages', []))
    if 'THINKING_ROWS_PROBE' in text:
        reasoning = [
            'First reasoning paragraph begins while the turn is still running and gives the Think row a streaming preview.\n\n',
            'Second reasoning paragraph completes after a blank line so the oracle summary advances to this first line.\n\n',
            'Third reasoning paragraph continues the active block and lets screenshots distinguish running shimmer from settled text.\n\n',
            'Final reasoning paragraph finishes before assistant prose starts, creating the paragraph-to-answer transition.\n\n',
        ]
        content = ''.join(
            f'{i}. thinking rows runtime evidence line with stable plain words for the transition fixture\n'
            for i in range(1, 31)
        )
        return reasoning, content
    return ['Auxiliary model call.\n\n'], 'ok\n'

def chunk(delta, finish=None, usage=False):
    obj = {
        'id': 'mock-thinking-rows-response', 'object': 'chat.completion.chunk', 'created': 1760000000,
        'model': 'mock-stream-v1',
        'choices': [{'index': 0, 'delta': delta, 'finish_reason': finish}],
    }
    if usage:
        obj['usage'] = {'prompt_tokens': 20, 'completion_tokens': 400, 'total_tokens': 420}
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
                    self.wfile.write(chunk({'reasoning_content': piece}).encode()); self.wfile.flush(); time.sleep(0.20)
            for line in content.splitlines(True):
                for piece in re.findall(r'.{1,16}', line, flags=re.S):
                    self.wfile.write(chunk({'content': piece}).encode()); self.wfile.flush(); time.sleep(0.035)
            self.wfile.write(chunk({}, 'stop', True).encode()); self.wfile.flush()
            self.wfile.write(b'data: [DONE]\n\n'); self.wfile.flush()
            log('request complete path=%s' % self.path)
        except (BrokenPipeError, ConnectionResetError):
            log('client closed path=%s' % self.path)
        self.close_connection = True

if __name__ == '__main__':
    log('server start port=%d' % PORT)
    ThreadingHTTPServer(('127.0.0.1', PORT), Handler).serve_forever()
