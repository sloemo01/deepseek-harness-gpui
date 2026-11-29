#!/usr/bin/env python3
"""Isolated runtime probe for sync-session-multiclient. Uses only stdlib; no copied payload caches."""
import base64, copy, http.client, json, os, secrets, shutil, signal, socket, subprocess, sys, tempfile, threading, time, traceback
from datetime import datetime, timezone
from urllib.parse import urlparse

OUT='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/sync-session-multiclient-residual'
TMP='/tmp/fleet60-sync-session-multiclient-residual-runtime'
BIN='/Users/devin/dsh-fleet60-runtime/dsh'
RUNTIME='/Users/devin/repos/deepseek-harness'
HOST_LAUNCH_COUNT=0

def utc():
    return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z')

def logline(log, kind, value):
    log.append({'time':utc(),'kind':kind,'value':value})

class DesktopHost:
    def __init__(self, root, log):
        self.root=root; self.log=log; self.proc=None; self.parent=None; self.secret=''
        self.url=''; self.cookie=''; self.launched_at=''
    def start(self, clean=True):
        if clean:
            shutil.rmtree(self.root, ignore_errors=True)
        os.makedirs(self.root+'/home/profiles', exist_ok=True)
        os.makedirs(self.root+'/work-a', exist_ok=True); os.makedirs(self.root+'/work-b', exist_ok=True); os.makedirs(self.root+'/work-c', exist_ok=True)
        # Reuse already-materialized shared payload entries through symlinks, but
        # keep the payload root lane-local so the shared cache's materialization
        # lock cannot poison this isolated host. Never copy the payload cache.
        payload=self.root+'/home/legacy-plugin-payload'
        os.makedirs(payload, exist_ok=True)
        shared_payload='/Users/devin/.dsh/legacy-plugin-payload'
        def rewritten_payload_json(value, hash_name, lane_root):
            if isinstance(value, dict):
                return {key: rewritten_payload_json(item, hash_name, lane_root) for key, item in value.items()}
            if isinstance(value, list):
                return [rewritten_payload_json(item, hash_name, lane_root) for item in value]
            if isinstance(value, str):
                marker='/' + hash_name + '/'
                if value.endswith('/' + hash_name):
                    return lane_root
                if marker in value:
                    return lane_root + '/' + value.split(marker, 1)[1]
            return value
        for name in os.listdir(shared_payload):
            if name in {'.materialize.lock', 'legacy-payload-materializer.config.json', 'legacy-payload-materializer.mjs'}:
                continue
            shared=shared_payload+'/'+name
            dst=payload+'/'+name
            if os.path.isdir(shared) and not os.path.islink(shared) and len(name) in (24, 32) and all(c in '0123456789abcdef' for c in name):
                # Mirror the large cache by symlink, but rewrite only the tiny
                # completion marker so package paths point at this lane-local
                # root rather than a deleted temp root captured in shared state.
                os.makedirs(dst, exist_ok=True)
                for sub in os.listdir(shared):
                    if sub == '.dsh-payload-complete.json':
                        continue
                    subdst=dst+'/'+sub
                    if not os.path.lexists(subdst):
                        os.symlink(shared+'/'+sub, subdst)
                marker=shared+'/.dsh-payload-complete.json'
                lane_marker=dst+'/.dsh-payload-complete.json'
                if os.path.exists(marker) and not os.path.exists(lane_marker):
                    with open(marker) as f: report=json.load(f)
                    report=rewritten_payload_json(report, name, dst)
                    with open(lane_marker,'w') as f: json.dump(report,f,indent=2)
            elif not os.path.lexists(dst):
                os.symlink(shared, dst)
        if clean or not os.path.exists(self.root+'/profile-desktop'):
            shutil.copytree('/Users/devin/.dsh/profiles/desktop', self.root+'/profile-desktop', dirs_exist_ok=True)
            shutil.rmtree(self.root+'/profile-desktop/desktop-backend', ignore_errors=True)
        parent, child = socket.socketpair()
        self.parent=parent
        child_fd=child.fileno()
        def move_to_ctl():
            if child_fd != 3:
                os.dup2(child_fd, 3)
                os.close(child_fd)
        env=os.environ.copy(); env['DSH_HOME']=self.root+'/home'; env['DSH_RUNTIME_DIR']=RUNTIME
        global HOST_LAUNCH_COUNT
        HOST_LAUNCH_COUNT += 1
        stderr_path=OUT+f'/desktop-host-{HOST_LAUNCH_COUNT}.stderr.log'
        self.launched_at=utc()
        # Fork/exec manually so the socket is genuinely inherited as fd 3; subprocess's
        # close_fds ordering can close a descriptor remapped in preexec_fn.
        pid=os.fork()
        if pid==0:
            try:
                if child_fd != 3:
                    os.dup2(child_fd,3)
                devnull=os.open('/dev/null',os.O_RDONLY)
                logfd=os.open(stderr_path,os.O_WRONLY|os.O_CREAT|os.O_TRUNC,0o600)
                os.dup2(devnull,0); os.dup2(logfd,1); os.dup2(logfd,2)
                os.chdir(self.root+'/work-a')
                os.execvpe(BIN,[BIN,'desktop-host',RUNTIME,self.root+'/profile-desktop'],env)
            except BaseException:
                os._exit(127)
        self.proc=pid
        child.close()
        self.file=self.parent.makefile('rb', buffering=0)
        first=self._read_frame(15)
        logline(self.log,'control-frame',first)
        if first.get('type')!='starting': raise RuntimeError('expected starting frame')
        self.secret=base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip('=')
        self.parent.sendall((json.dumps({'type':'desktop-auth','secret':self.secret},separators=(',',':'))+'\n').encode())
        self.cookie='dsh-desktop-session='+self.secret
        deadline=time.time()+240
        while time.time()<deadline:
            frame=self._read_frame(max(1,deadline-time.time()))
            logline(self.log,'control-frame',frame)
            if frame.get('type')=='ready':
                self.url=frame['url'].rstrip('/')
                return
            if frame.get('type')=='fatal': raise RuntimeError('desktop host fatal: '+frame.get('message',''))
        raise TimeoutError('desktop host did not become ready')
    def _read_frame(self, timeout):
        self.parent.settimeout(timeout)
        line=self.file.readline()
        if not line: raise EOFError('control channel closed')
        return json.loads(line.decode())
    def shutdown(self):
        try:
            if self.parent:
                self.parent.sendall(b'{"type":"shutdown"}\n')
        except Exception: pass
        try:
            if self.proc:
                deadline=time.time()+8
                while time.time()<deadline:
                    done,status=os.waitpid(self.proc,os.WNOHANG)
                    if done==self.proc: break
                    time.sleep(0.1)
                else:
                    os.kill(self.proc,signal.SIGKILL)
                    try: os.waitpid(self.proc,0)
                    except Exception: pass
        except Exception:
            try: os.kill(self.proc,signal.SIGKILL)
            except Exception: pass
        try:
            if self.parent: self.parent.close()
        except Exception: pass

def unary(host, endpoint, args, timeout=15):
    rpc='r-'+secrets.token_hex(8)
    body=json.dumps({'type':'client-request','rpcId':rpc,'method':endpoint,'payload':{'args':args}},separators=(',',':'))
    p=urlparse(host.url)
    conn=http.client.HTTPConnection(p.hostname,p.port,timeout=timeout)
    conn.request('POST','/api/'+endpoint,body=body,headers={'content-type':'application/json','cookie':host.cookie,'origin':host.url})
    res=conn.getresponse(); raw=res.read(); conn.close()
    entry={'time':utc(),'endpoint':endpoint,'status':res.status,'raw':raw.decode('utf-8','replace')}
    if res.status!=200: raise RuntimeError(endpoint+' HTTP '+str(res.status)+': '+raw[:200].decode('utf8','replace'))
    outer=json.loads(raw)
    result=outer.get('result') or {}
    entry['result']=result
    if result.get('ok') is True: return result.get('value'), entry
    return {'__remote_error__':result.get('error')}, entry

class WS:
    def __init__(self, host, endpoint, args, name):
        self.name=name; self.host=host; self.endpoint=endpoint; self.frames=[]; self.errors=[]; self.closed=False
        p=urlparse(host.url); self.sock=socket.create_connection((p.hostname,p.port),timeout=8)
        key=base64.b64encode(secrets.token_bytes(16)).decode()
        req=(f"GET /api/remote.mux HTTP/1.1\r\nHost: {p.hostname}:{p.port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nCookie: {host.cookie}\r\nOrigin: {host.url}\r\n\r\n")
        self.sock.sendall(req.encode())
        data=b''
        while b'\r\n\r\n' not in data: data+=self.sock.recv(4096)
        head=data.split(b'\r\n\r\n',1)[0].decode('latin1')
        self.status=head.split('\r\n',1)[0]
        if ' 101 ' not in self.status: raise RuntimeError(name+' websocket handshake: '+self.status+' '+head)
        self.stream_id='s-'+secrets.token_hex(8)
        self.send_json({'type':'open','streamId':self.stream_id,'endpoint':endpoint,'payload':{'args':args}})
    def _exact(self,n):
        out=b''
        while len(out)<n:
            part=self.sock.recv(n-len(out))
            if not part: raise EOFError('websocket closed')
            out+=part
        return out
    def send_json(self,obj):
        data=json.dumps(obj,separators=(',',':')).encode(); header=bytearray([0x81])
        ln=len(data)
        if ln<126: header.append(0x80|ln)
        elif ln<65536: header += bytes([0x80|126])+ln.to_bytes(2,'big')
        else: header += bytes([0x80|127])+ln.to_bytes(8,'big')
        mask=secrets.token_bytes(4); header+=mask
        self.sock.sendall(bytes(header)+bytes(b^mask[i%4] for i,b in enumerate(data)))
    def recv_one(self,timeout):
        deadline=time.time()+timeout
        while True:
            remaining=deadline-time.time()
            if remaining<=0: raise socket.timeout('websocket logical receive deadline')
            self.sock.settimeout(remaining)
            b=self._exact(2); op=b[0]&15; masked=b[1]&128; ln=b[1]&127
            if ln==126: ln=int.from_bytes(self._exact(2),'big')
            elif ln==127: ln=int.from_bytes(self._exact(8),'big')
            mask=self._exact(4) if masked else b''; payload=self._exact(ln)
            if masked: payload=bytes(x^mask[i%4] for i,x in enumerate(payload))
            if op==9:
                # pong
                old=self.sock.gettimeout(); self.sock.settimeout(2); self.sock.sendall(b'\x8a\x80'+secrets.token_bytes(4)); self.sock.settimeout(old); continue
            if op==8: self.closed=True; raise EOFError('websocket close frame')
            if op!=1: continue
            frame=json.loads(payload.decode())
            if frame.get('streamId')==self.stream_id:
                self.frames.append({'time':utc(),'frame':copy.deepcopy(frame)})
                return frame
    def close(self):
        try: self.sock.close()
        except Exception: pass

def collect(ws, seconds, predicate=None):
    end=time.time()+seconds; got=[]
    while time.time()<end:
        try: fr=ws.recv_one(max(0.1,end-time.time()))
        except (socket.timeout,TimeoutError): break
        except Exception as e: ws.errors.append({'time':utc(),'error':repr(e)}); break
        if predicate is None or predicate(fr): got.append(fr)
    return got

def main():
    log=[]; result={'started_at':utc(),'checks':{},'artifacts':{},'errors':[]}
    host=DesktopHost(TMP,log)
    sockets=[]
    try:
        host.start()
        result['launch']={'launched_at':host.launched_at,'ready_at':utc(),'url':host.url,'cookie_present':bool(host.cookie)}
        # Basic endpoint availability.
        try:
            value,entry=unary(host,'session/list',{'_request':{}})
            logline(log,'unary',entry); result['checks']['session_list_available']={'ok':True,'value':value}
        except Exception as e:
            result['checks']['session_list_available']={'ok':False,'error':repr(e)}
            raise
        suffix=str(int(time.time()))
        a='smc-a-'+suffix; b='smc-b-'+suffix
        c='smc-c-'+suffix
        for sid,wd in [(a,TMP+'/work-a'),(b,TMP+'/work-b'),(c,TMP+'/work-c')]:
            value,entry=unary(host,'session/create',{'request':{'sessionId':sid,'cwd':wd}})
            logline(log,'unary',entry); result['checks']['create_'+sid]=value
        # Force backend projection token allocation for B before control/follow reads.
        try:
            value,entry=unary(host,'session/projections',{'request':{'sessionId':b}})
            logline(log,'unary',entry); result['checks']['projection_b_initial']=value
        except Exception as e: result['checks']['projection_b_initial']={'error':repr(e)}
        # Open two control streams and two follows for session A.
        ctl1=WS(host,'session/control',{},'control-1'); ctl2=WS(host,'session/control',{},'control-2')
        sockets += [ctl1,ctl2]
        base1=ctl1.recv_one(8); base2=ctl2.recv_one(8)
        result['checks']['control_baselines']={'first_type':base1.get('value',{}).get('type'),'second_type':base2.get('value',{}).get('type'),'both_baseline':base1.get('value',{}).get('type')=='baseline' and base2.get('value',{}).get('type')=='baseline'}
        follow_req={'request':{'address':{'kind':'session','sessionId':a},'activate':False,'assistantStream':True,'maxMessages':20}}
        f1=WS(host,'session/follow',follow_req,'follow-1'); f2=WS(host,'session/follow',follow_req,'follow-2')
        sockets += [f1,f2]
        snap1=f1.recv_one(8); snap2=f2.recv_one(8)
        result['checks']['follow_snapshots']={'first_type':snap1.get('value',{}).get('type'),'second_type':snap2.get('value',{}).get('type'),'both_snapshot':snap1.get('value',{}).get('type')=='snapshot' and snap2.get('value',{}).get('type')=='snapshot'}
        # Rename A. Oracle expectation: exactly one title event at the same seq on both follow clients.
        value,entry=unary(host,'session/rename',{'request':{'sessionId':a,'title':'sync probe title'}})
        logline(log,'unary',entry); result['checks']['rename_result']=value
        rename_seq=(value or {}).get('seq') if isinstance(value,dict) else None
        def is_title(fr):
            v=fr.get('value') or {}; ev=v.get('event') or {}; return v.get('type')=='event' and ev.get('type')=='session/title'
        t1=collect(f1,4,is_title); t2=collect(f2,4,is_title)
        def seqs(xs): return [((x.get('value') or {}).get('event') or {}).get('seq') for x in xs]
        result['checks']['rename_follow_events']={'client1_count':len(t1),'client2_count':len(t2),'client1_seqs':seqs(t1),'client2_seqs':seqs(t2),'expected_seq':rename_seq,'exactly_once_each':len(t1)==1 and len(t2)==1}
        # Collect control frames after rename.
        c1=collect(ctl1,1.5); c2=collect(ctl2,1.5)
        proj1=[x for x in c1 if (x.get('value') or {}).get('type')=='projection']
        proj2=[x for x in c2 if (x.get('value') or {}).get('type')=='projection']
        result['checks']['control_projection_after_rename']={'client1':proj1,'client2':proj2,'correct_session_frames_client1':sum(1 for x in proj1 if (x.get('value') or {}).get('sessionId')==a),'wrong_session_frames_client1':sum(1 for x in proj1 if (x.get('value') or {}).get('sessionId')==b)}
        # Concurrent duplicate prompt request ids.
        req={'requestId':'smc-rid-'+suffix,'sessionId':a,'mode':'queue','content':[{'type':'text','text':'sync duplicate probe'}], 'clientTimeZone':'UTC'}
        out=[]
        def doprompt():
            try: out.append(unary(host,'session/prompt',{'request':req},timeout=20))
            except Exception as e: out.append(({'__exception__':repr(e)},{'error':repr(e)}))
        threads=[threading.Thread(target=doprompt),threading.Thread(target=doprompt)]
        for t in threads:t.start()
        for t in threads:t.join(25)
        vals=[]; entries=[]
        for v,e in out: vals.append(v); entries.append(e); logline(log,'unary',e)
        result['checks']['duplicate_prompt_responses']=vals
        time.sleep(2.5)
        rid='smc-rid-'+suffix
        def carries_rid(fr):
            return rid in json.dumps(fr.get('value') or {})
        pe1=collect(f1,4,carries_rid); pe2=collect(f2,4,carries_rid)
        def rid_seqs(xs):
            out=[]
            for x in xs:
                ev=(x.get('value') or {}).get('event') or {}
                if 'seq' in ev: out.append(ev.get('seq'))
            return sorted(set(out))
        result['checks']['duplicate_prompt_live_events']={'client1_frames':pe1,'client2_frames':pe2,'client1_distinct_seqs':rid_seqs(pe1),'client2_distinct_seqs':rid_seqs(pe2),'exactly_one_distinct_seq':len(rid_seqs(pe1))==1 and len(rid_seqs(pe2))==1}
        pc1=collect(ctl1,1.5); pc2=collect(ctl2,1.5)
        pp1=[x for x in pc1 if (x.get('value') or {}).get('type')=='projection']
        pp2=[x for x in pc2 if (x.get('value') or {}).get('type')=='projection']
        result['checks']['control_projection_after_prompt']={'client1':pp1,'client2':pp2,'correct_session_frames_client1':sum(1 for x in pp1 if (x.get('value') or {}).get('sessionId')==a),'wrong_session_frames_client1':sum(1 for x in pp1 if (x.get('value') or {}).get('sessionId')==b)}
        # Read durable events and count request id occurrences.
        try:
            page,entry=unary(host,'session/events',{'request':{'address':{'kind':'session','sessionId':a},'maxMessages':100}})
            logline(log,'unary',entry); result['checks']['events_page_after_prompt']=page
            txt=json.dumps(page)
            result['checks']['duplicate_prompt_durable']={'requestId_occurrences':txt.count('smc-rid-'+suffix),'exactly_one_request_id':txt.count('smc-rid-'+suffix)==1}
        except Exception as e: result['checks']['duplicate_prompt_durable']={'error':repr(e)}
        # Oracle title ownership/normalization probe. The service owner strips
        # terminal controls and bidi/invisible characters, collapses whitespace,
        # and returns the accepted normalized title. A raw pass-through is a defect.
        malformed='\u001b[31m  evil\n\t\u202etitle'
        try:
            value,entry=unary(host,'session/rename',{'request':{'sessionId':c,'title':malformed}})
            logline(log,'unary',entry)
            result['checks']['rename_malformed']={'input':malformed,'response':value,'oracle_expected_normalized':'evil title','returned_raw_input':isinstance(value,dict) and value.get('title')==malformed,'returned_oracle_normalized':isinstance(value,dict) and value.get('title')=='evil title'}
        except Exception as e:
            result['checks']['rename_malformed']={'input':malformed,'error':repr(e),'oracle_expected_normalized':'evil title'}
        # Restart the Host against the same profile/persistence root. Then make A
        # the first live projection attachment and read B without activating it.
        # Oracle object identity makes those independent; Rust's two numeric token
        # spaces collide if B's cold facade receives token 1 already used by live A.
        host2=None
        try:
            host.shutdown()
            result['checks']['first_host_shutdown']={'time':utc()}
            host2=DesktopHost(TMP,log)
            host2.start(clean=False)
            result['checks']['second_host_launch']={'launched_at':host2.launched_at,'ready_at':utc(),'url':host2.url}
            collision_title='collision owner title'
            value,entry=unary(host2,'session/rename',{'request':{'sessionId':a,'title':collision_title}})
            logline(log,'unary',entry); result['checks']['restart_rename_a']=value
            value,entry=unary(host2,'session/projections',{'request':{'sessionId':b}})
            logline(log,'unary',entry); result['checks']['cold_projection_b_after_restart']=value
            vals=(value or {}).get('values') if isinstance(value,dict) else {}
            if not isinstance(vals,dict): vals={}
            result['checks']['cold_projection_collision']={
              'live_a_title':collision_title,
              'cold_b_title':vals.get('title'),
              'cold_b_workingDirectory':(vals.get('workingDirectory') if isinstance(vals.get('workingDirectory'),(str,type(None))) else None),
              'expected_b_workingDirectory':TMP+'/work-b',
              'wrongly_inherits_live_a_title':vals.get('title')==collision_title,
              'wrongly_inherits_live_a_workingDirectory':vals.get('workingDirectory')==TMP+'/work-a',
              'correct_b_title':vals.get('title') is None,
              'correct_b_workingDirectory':vals.get('workingDirectory')==TMP+'/work-b',
            }
            host2.shutdown()
        except Exception as e:
            result['checks']['cold_projection_collision']={'error':repr(e)}
        finally:
            if host2 is not None:
                host2.shutdown()
        result['status']='completed'
    except Exception as e:
        result['status']='error'; result['errors'].append({'time':utc(),'error':repr(e),'traceback':traceback.format_exc()})
    finally:
        for ws in sockets:
            try: ws.close()
            except Exception: pass
        host.shutdown()
        result['websocket_frames']={ws.name:[x['frame'] for x in ws.frames] for ws in sockets}
        result['websocket_errors']={ws.name:ws.errors for ws in sockets}
        result['finished_at']=utc(); result['control_log']=log
        with open(OUT+'/runtime-result.json','w') as f: json.dump(result,f,indent=2)
        # Keep only small logs/config. Remove runtime state and symlinked-home tree; never the shared target.
        try:
            stderr_path=TMP+'/desktop-host.stderr'
            if os.path.exists(stderr_path) and os.path.getsize(stderr_path)<2_000_000:
                shutil.copyfile(stderr_path, OUT+'/desktop-host.stderr.log')
        except Exception: pass
        shutil.rmtree(TMP, ignore_errors=True)
    return 0 if result.get('status')=='completed' else 1
if __name__=='__main__': sys.exit(main())
