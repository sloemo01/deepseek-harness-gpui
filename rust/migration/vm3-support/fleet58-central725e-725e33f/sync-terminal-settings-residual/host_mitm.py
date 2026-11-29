#!/usr/bin/env python3
"""Evidence-only desktop Host control-channel MITM used by fleet57 validation.
It forwards every control/TCP byte while capturing the parent-owned cookie only in
process memory. No secret is written to disk; proxy logs contain methods, paths,
and stream endpoints only.
"""
import asyncio, json, os, queue, re, signal, socket, subprocess, sys, threading, time
from datetime import datetime, timezone
from pathlib import Path
from urllib.parse import urlparse

REAL = '/Users/devin/dsh-fleet58-runtime/dsh'
CONTROL_FD = 3
TMP = Path(os.environ.get('DSH58_MITM_DIR', '/tmp/dsh58-sync-terminal-settings-runtime'))
LOG = TMP / 'proxy-events.jsonl'
META = TMP / 'mitm-generations.jsonl'
REALD = '/Users/devin/dsh-fleet58-runtime'

def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

def log(kind, **kw):
    try:
        TMP.mkdir(parents=True, exist_ok=True)
        with LOG.open('a') as f:
            f.write(json.dumps({'utc': utc(), 'kind': kind, 'wrapperPid': os.getpid(), **kw}, sort_keys=True) + '\n')
    except Exception:
        pass

def meta(**kw):
    try:
        TMP.mkdir(parents=True, exist_ok=True)
        with META.open('a') as f:
            f.write(json.dumps({'utc': utc(), 'wrapperPid': os.getpid(), **kw}, sort_keys=True) + '\n')
    except Exception:
        pass

state = {
    'cookie': None,
    'cookie_lock': threading.Lock(),
    'actual_port': None,
}

def inject_cookie_and_connection(header_bytes):
    try:
        text = header_bytes.decode('iso-8859-1')
    except Exception:
        return header_bytes, {'parse': False}
    parts = text.split('\r\n')
    if not parts or ' ' not in parts[0]:
        return header_bytes, {'parse': False}
    bits = parts[0].split(' ')
    method, target = bits[0], bits[1] if len(bits) > 1 else ''
    is_upgrade = any(line.lower() == 'upgrade: websocket' for line in parts[1:])
    with state['cookie_lock']:
        cookie = state['cookie']
    out = [parts[0]]
    saw_cookie = False
    saw_connection = False
    for line in parts[1:]:
        lower = line.lower()
        if lower.startswith('cookie:'):
            saw_cookie = True
            # Do not copy or log the presented secret. Reinsert the parent-owned
            # value exactly for both GPUI and validation clients.
            if cookie:
                out.append('Cookie: ' + cookie)
            else:
                out.append(line)
        elif lower.startswith('connection:') and not is_upgrade:
            saw_connection = True
            out.append('Connection: close')
        else:
            out.append(line)
    if cookie and not saw_cookie:
        # Insert beside the other entity-agnostic headers; ordering is not semantically significant.
        insert_at = 1
        out.insert(insert_at, 'Cookie: ' + cookie)
    if not is_upgrade and not saw_connection:
        out.insert(1, 'Connection: close')
    info = {'parse': True, 'method': method, 'path': target, 'websocket': is_upgrade, 'cookieInjected': bool(cookie)}
    return '\r\n'.join(out).encode('iso-8859-1'), info

async def forward_ws_client(reader, writer):
    """Forward client websocket bytes exactly while decoding only open-frame endpoints."""
    try:
        while True:
            head = await reader.readexactly(2)
            first, second = head[0], head[1]
            opcode = first & 0x0f
            masked = bool(second & 0x80)
            length = second & 0x7f
            ext = b''
            if length == 126:
                ext = await reader.readexactly(2)
                length = int.from_bytes(ext, 'big')
            elif length == 127:
                ext = await reader.readexactly(8)
                length = int.from_bytes(ext, 'big')
            mask = await reader.readexactly(4) if masked else b''
            payload = await reader.readexactly(length) if length else b''
            frame = head + ext + mask + payload
            writer.write(frame)
            await writer.drain()
            if opcode == 1 and length <= 1024 * 1024:
                plain = bytearray(payload)
                if masked:
                    for i in range(len(plain)):
                        plain[i] ^= mask[i % 4]
                try:
                    value = json.loads(bytes(plain).decode('utf-8'))
                    if value.get('type') == 'open':
                        log('ws-open', streamId=value.get('streamId'), endpoint=value.get('endpoint'))
                except Exception:
                    pass
    except (asyncio.IncompleteReadError, ConnectionError, OSError):
        pass
    finally:
        try: writer.close()
        except Exception: pass

async def pipe(reader, writer):
    try:
        while True:
            data = await reader.read(65536)
            if not data: break
            writer.write(data)
            await writer.drain()
    except (ConnectionError, OSError):
        pass
    finally:
        try: writer.close()
        except Exception: pass

async def handle_client(client_reader, client_writer):
    target_writer = None
    try:
        header = await asyncio.wait_for(client_reader.readuntil(b'\r\n\r\n'), timeout=10)
        forwarded, info = inject_cookie_and_connection(header)
        port = state['actual_port']
        if not port:
            client_writer.close(); return
        target_reader, target_writer = await asyncio.open_connection('127.0.0.1', port)
        target_writer.write(forwarded)
        await target_writer.drain()
        if info.get('websocket'):
            log('ws-connect', path=info.get('path'))
            await asyncio.gather(pipe(target_reader, client_writer), forward_ws_client(client_reader, target_writer), return_exceptions=True)
        else:
            log('http-request', method=info.get('method'), path=info.get('path'))
            await asyncio.gather(pipe(target_reader, client_writer), pipe(client_reader, target_writer), return_exceptions=True)
    except (asyncio.IncompleteReadError, asyncio.TimeoutError, ConnectionError, OSError):
        pass
    finally:
        try: client_writer.close()
        except Exception: pass
        if target_writer:
            try: target_writer.close()
            except Exception: pass

def proxy_thread(actual_port, port_queue):
    async def run():
        state['actual_port'] = actual_port
        server = await asyncio.start_server(handle_client, '127.0.0.1', 0)
        port = server.sockets[0].getsockname()[1]
        port_queue.put(port)
        log('proxy-listening', actualPort=actual_port, proxyPort=port)
        async with server:
            await server.serve_forever()
    try:
        asyncio.run(run())
    except Exception as error:
        log('proxy-error', error=repr(error))

class ControlProxy:
    def __init__(self):
        self.parent = socket.socket(fileno=CONTROL_FD)
        self.real_parent, self.real_child = socket.socketpair()
        self.real_pid = None
        self.stopping = threading.Event()
        self.proxy_port_queue = queue.Queue()
        self.proxy_started = False
        self.write_locks = {self.parent: threading.Lock(), self.real_parent: threading.Lock()}

    def spawn_real(self, argv):
        childfd = self.real_child.fileno()
        actions = [(os.POSIX_SPAWN_DUP2, childfd, CONTROL_FD)]
        if childfd != CONTROL_FD:
            actions.append((os.POSIX_SPAWN_CLOSE, childfd))
        env = os.environ.copy()
        self.real_pid = os.posix_spawn(REAL, [REAL] + argv, env, file_actions=actions)
        self.real_child.close()
        meta(event='real-host-spawned', realPid=self.real_pid, argv=argv)

    @staticmethod
    def write_frame(sock, frame, lock):
        if not frame.endswith(b'\n'):
            frame += b'\n'
        with lock:
            sock.sendall(frame)

    def parent_to_real(self):
        buf = b''
        try:
            while not self.stopping.is_set():
                chunk = self.parent.recv(65536)
                if not chunk: break
                buf += chunk
                while b'\n' in buf:
                    line, buf = buf.split(b'\n', 1)
                    try:
                        value = json.loads(line.decode('utf-8'))
                        if value.get('type') == 'desktop-auth' and isinstance(value.get('secret'), str):
                            with state['cookie_lock']:
                                state['cookie'] = 'dsh-desktop-session=' + value['secret']
                            log('control-desktop-auth-captured', secret='redacted')
                        else:
                            log('control-parent-frame', type=value.get('type'))
                    except Exception:
                        log('control-parent-frame-unparsed')
                    self.write_frame(self.real_parent, line, self.write_locks[self.real_parent])
        except (OSError, ValueError):
            pass
        finally:
            self.stopping.set()
            log('control-parent-eof')

    def real_to_parent(self):
        buf = b''
        try:
            while not self.stopping.is_set():
                chunk = self.real_parent.recv(65536)
                if not chunk: break
                buf += chunk
                while b'\n' in buf:
                    line, buf = buf.split(b'\n', 1)
                    out = line
                    try:
                        value = json.loads(line.decode('utf-8'))
                        typ = value.get('type')
                        log('control-host-frame', type=typ)
                        if typ == 'ready' and isinstance(value.get('url'), str):
                            actual = urlparse(value['url'])
                            actual_port = actual.port
                            if actual_port and not self.proxy_started:
                                self.proxy_started = True
                                threading.Thread(target=proxy_thread, args=(actual_port, self.proxy_port_queue), daemon=True).start()
                                proxy_port = self.proxy_port_queue.get(timeout=5)
                                value['url'] = f'http://127.0.0.1:{proxy_port}'
                                out = json.dumps(value, separators=(',', ':')).encode('utf-8')
                                meta(event='host-ready', realPid=self.real_pid, actualPort=actual_port, proxyPort=proxy_port, proxyUrl=value['url'])
                    except Exception:
                        pass
                    self.write_frame(self.parent, out, self.write_locks[self.parent])
        except (OSError, ValueError):
            pass
        finally:
            self.stopping.set()
            log('control-real-eof')

    def terminate_real(self):
        if self.real_pid:
            try: os.kill(self.real_pid, signal.SIGTERM)
            except ProcessLookupError: pass
            except Exception: pass

    def run(self, argv):
        TMP.mkdir(parents=True, exist_ok=True)
        meta(event='wrapper-started', argv=argv)
        self.spawn_real(argv)
        threads = [threading.Thread(target=self.parent_to_real, daemon=True), threading.Thread(target=self.real_to_parent, daemon=True)]
        for thread in threads: thread.start()
        def stop(_signum=None, _frame=None):
            self.stopping.set()
            self.terminate_real()
        signal.signal(signal.SIGTERM, stop)
        signal.signal(signal.SIGINT, stop)
        while not self.stopping.is_set():
            # Reap the real child; if it exits independently, the control socket closes
            # and the forwarding threads terminate this wrapper as well.
            try:
                pid, _status = os.waitpid(self.real_pid, os.WNOHANG)
                if pid == self.real_pid:
                    meta(event='real-host-exited', realPid=self.real_pid)
                    self.stopping.set()
                    break
            except ChildProcessError:
                self.stopping.set(); break
            time.sleep(0.1)
        self.terminate_real()
        try: self.parent.close()
        except Exception: pass
        try: self.real_parent.close()
        except Exception: pass
        meta(event='wrapper-exiting')
        time.sleep(0.1)

if __name__ == '__main__':
    if not Path(REAL).exists():
        print('fresh dsh binary missing', file=sys.stderr)
        sys.exit(2)
    try:
        ControlProxy().run(sys.argv[1:])
    except Exception as error:
        log('wrapper-fatal', error=repr(error))
        raise
