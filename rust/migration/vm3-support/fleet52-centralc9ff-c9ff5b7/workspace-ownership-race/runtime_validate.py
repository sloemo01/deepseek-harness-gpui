#!/usr/bin/env python3
"""Runtime probe for fleet52 workspace-ownership-race. stdlib only; small JSON/log artifacts only."""
import base64, copy, hashlib, http.client, json, os, secrets, shutil, signal, socket, subprocess, sys, threading, time
from datetime import datetime, timezone
from urllib.parse import urlparse

ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/workspace-ownership-race'
TMP='/tmp/dsh52-workspace-ownership-race-runtime'
BIN='/tmp/dshcentralrel-target/release/dsh'
MANIFEST='/Users/devin/dsh-fleet52-runtime/build-manifest.json'
RUNTIME='/Users/devin/repos/deepseek-harness'
EXPECTED_COMMIT='c9ff5b7565c004d124b2c523119c712b01256938'
LOCK='/tmp/dsh52-runtime-lock'
LANE='workspace-ownership-race'

def acquire_runtime_lock(max_seconds=1500):
    """Serialize all product-process launches. Returns (acquired, owner_text, waited_seconds)."""
    started=time.time()
    while True:
        try:
            os.mkdir(LOCK)
            owner='lane=%s\npid=%s\nacquired=%s\n' % (LANE,os.getpid(),utc())
            with open(os.path.join(LOCK,'owner'),'w') as f: f.write(owner)
            return True,owner,time.time()-started
        except FileExistsError:
            try:
                with open(os.path.join(LOCK,'owner')) as f: owner=f.read()
            except Exception as exc:
                owner='owner unreadable: '+repr(exc)
            if time.time()-started >= max_seconds:
                return False,owner,time.time()-started
            time.sleep(0.005)

def release_runtime_lock():
    try: os.unlink(os.path.join(LOCK,'owner'))
    except FileNotFoundError: pass
    try: os.rmdir(LOCK)
    except OSError: pass

def utc():
    return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z')

def sha256(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()

def jwrite(name,obj):
    with open(os.path.join(ART,name),'w') as f: json.dump(obj,f,indent=2,sort_keys=True)

class DesktopHost:
    def __init__(self, root, label):
        self.root=root; self.label=label; self.proc=None; self.parent=None; self.secret=''
        self.url=''; self.cookie=''; self.launched_at=''; self.ready_at=''; self.stderr_path=os.path.join(root,label+'.stderr.log')
    def start(self):
        parent, child = socket.socketpair()
        self.parent=parent
        child_fd=child.fileno()
        env=os.environ.copy(); env['DSH_HOME']=self.root+'/home'; env['DSH_RUNTIME_DIR']=RUNTIME
        self.launched_at=utc()
        pid=os.fork()
        if pid==0:
            try:
                if child_fd != 3:
                    os.dup2(child_fd,3)
                devnull=os.open('/dev/null',os.O_RDONLY)
                logfd=os.open(self.stderr_path,os.O_WRONLY|os.O_CREAT|os.O_TRUNC,0o600)
                os.dup2(devnull,0); os.dup2(logfd,1); os.dup2(logfd,2)
                os.chdir(self.root+'/work')
                try: os.setsid()
                except Exception: pass
                os.execvpe(BIN,[BIN,'desktop-host',RUNTIME,self.root+'/profile-desktop'],env)
            except BaseException:
                os._exit(127)
        self.proc=pid
        child.close()
        self.file=self.parent.makefile('rb', buffering=0)
        first=self._read_frame(20)
        if first.get('type')!='starting': raise RuntimeError(self.label+' expected starting frame, got '+repr(first))
        self.secret=base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip('=')
        self.parent.sendall((json.dumps({'type':'desktop-auth','secret':self.secret},separators=(',',':'))+'\n').encode())
        deadline=time.time()+100
        while time.time()<deadline:
            frame=self._read_frame(max(1,deadline-time.time()))
            if frame.get('type')=='ready':
                self.url=frame['url'].rstrip('/')
                self.cookie='dsh-desktop-session='+self.secret
                self.ready_at=utc()
                return
            if frame.get('type')=='fatal': raise RuntimeError(self.label+' fatal: '+frame.get('message',''))
        raise TimeoutError(self.label+' did not become ready')
    def _read_frame(self, timeout):
        self.parent.settimeout(timeout)
        line=self.file.readline()
        if not line: raise EOFError(self.label+' control channel closed')
        return json.loads(line.decode())
    def shutdown(self, graceful=True):
        if not self.proc: return
        if graceful:
            try: self.parent.sendall(b'{"type":"shutdown"}\n')
            except Exception: pass
            deadline=time.time()+10
            while time.time()<deadline:
                done,status=os.waitpid(self.proc,os.WNOHANG)
                if done==self.proc:
                    self.proc=None; break
                time.sleep(0.1)
        if self.proc:
            try: os.killpg(self.proc,signal.SIGKILL)
            except ProcessLookupError: pass
            except PermissionError:
                try: os.kill(self.proc,signal.SIGKILL)
                except ProcessLookupError: pass
            try: os.waitpid(self.proc,0)
            except Exception: pass
            self.proc=None
        try: self.parent.close()
        except Exception: pass

def unary(host, endpoint, args, timeout=15):
    rpc='r-'+secrets.token_hex(8)
    body=json.dumps({'type':'client-request','rpcId':rpc,'method':endpoint,'payload':{'args':args}},separators=(',',':'))
    p=urlparse(host.url)
    conn=http.client.HTTPConnection(p.hostname,p.port,timeout=timeout)
    conn.request('POST','/api/'+endpoint,body=body,headers={'content-type':'application/json','cookie':host.cookie,'origin':host.url})
    res=conn.getresponse(); raw=res.read(); conn.close()
    entry={'time':utc(),'endpoint':endpoint,'status':res.status,'raw':raw.decode('utf-8','replace')}
    if res.status!=200:
        entry['exception']='HTTP '+str(res.status)
        return {'__http_error__':res.status,'raw':entry['raw']},entry
    outer=json.loads(raw)
    result=outer.get('result') or {}
    entry['result']=result
    if result.get('ok') is True: return result.get('value'),entry
    return {'__remote_error__':result.get('error')},entry

def call(result, host, endpoint, args, timeout=15):
    value,entry=unary(host,endpoint,args,timeout)
    result['calls'].append({'host':host.label,**entry})
    return value

def session_id(value):
    return value.get('sessionId') if isinstance(value,dict) else None

def is_error(value):
    return isinstance(value,dict) and ('__remote_error__' in value or '__http_error__' in value or '__exception__' in value)

def error_code(value):
    err=value.get('__remote_error__') if isinstance(value,dict) else None
    return err.get('code') if isinstance(err,dict) else None

def main():
    os.makedirs(ART,exist_ok=True)
    result={'started_at':utc(),'calls':[],'checks':{},'artifacts':{},'errors':[]}
    manifest=json.load(open(MANIFEST))
    st=os.stat(BIN)
    result['binary_verification']={
      'manifest_path':MANIFEST,'candidate_commit':manifest.get('candidate_commit'),'commit_matches':manifest.get('candidate_commit')==EXPECTED_COMMIT,
      'built_at':manifest.get('built_at'),'binary':'dsh','sha256':sha256(BIN),'manifest_sha256':manifest['files']['dsh']['sha256'],
      'sha256_matches':sha256(BIN)==manifest['files']['dsh']['sha256'],'mtime_epoch':st.st_mtime,'size':st.st_size,
      'manifest_size':manifest['files']['dsh']['size'],'size_matches':st.st_size==manifest['files']['dsh']['size'],
      'verified_at':utc(),
    }
    shutil.copyfile(MANIFEST,os.path.join(ART,'build-manifest-copy.json'))
    jwrite('binary-verification.json',result['binary_verification'])
    if not (result['binary_verification']['commit_matches'] and result['binary_verification']['sha256_matches'] and result['binary_verification']['size_matches']):
        result['errors'].append('binary freshness verification failed'); jwrite('runtime-result.json',result); return 2
    shutil.rmtree(TMP,ignore_errors=True)
    os.makedirs(TMP+'/home/profiles',exist_ok=True); os.makedirs(TMP+'/work',exist_ok=True)
    os.symlink('/Users/devin/.dsh/legacy-plugin-payload',TMP+'/home/legacy-plugin-payload')
    shutil.copytree('/Users/devin/.dsh/profiles/desktop',TMP+'/profile-desktop')
    shutil.rmtree(TMP+'/profile-desktop/desktop-backend',ignore_errors=True)
    lock_acquired,lock_owner,lock_waited=acquire_runtime_lock()
    result['runtime_lock']={'path':LOCK,'acquired':lock_acquired,'waited_seconds':lock_waited,'owner_observed_or_written':lock_owner,'checked_at':utc()}
    if not lock_acquired:
        result['status']='blocked'; result['errors'].append('runtime lock held by another lane; no product process was launched')
        result['finished_at']=utc(); jwrite('runtime-result.json',result)
        return 75
    suffix=str(int(time.time()))
    held='wo-held-'+suffix
    cwd=TMP+'/work'
    a=b=c=None
    try:
        a=DesktopHost(TMP,'host-a'); a.start()
        result['checks']['launch_a']={'launched_at':a.launched_at,'ready_at':a.ready_at,'url':a.url}
        req={'request':{'sessionId':held,'cwd':cwd}}
        initial=call(result,a,'session/create',req)
        result['checks']['initial_create']=initial
        # Same-process concurrent duplicate prevention.
        responses=[]; entries=[]; entries_lock=threading.Lock()
        def worker():
            v,e=unary(a,'session/create',copy.deepcopy(req),timeout=20)
            with entries_lock:
                responses.append(v); entries.append(e)
        threads=[threading.Thread(target=worker) for _ in range(8)]
        for t in threads:t.start()
        for t in threads:t.join(25)
        for e in entries: result['calls'].append({'host':'host-a','concurrent':True,**e})
        ids=[session_id(v) for v in responses]
        result['checks']['same_process_concurrent_create']={'response_count':len(responses),'ids':ids,'errors':[v for v in responses if is_error(v)],'all_initial_id':all(x==held for x in ids),'distinct_ids':sorted(set(x for x in ids if x))}
        # Start a second live Host against the same profile/session root while A owns the writer.
        b=DesktopHost(TMP,'host-b'); b.start()
        result['checks']['launch_b']={'launched_at':b.launched_at,'ready_at':b.ready_at,'url':b.url}
        contender=call(result,b,'session/create',copy.deepcopy(req),timeout=20)
        result['checks']['cross_process_create_while_writer_held']=contender
        contender_id=session_id(contender)
        result['checks']['cross_process_create_assessment']={
          'returned_session_id':contender_id,'is_error':is_error(contender),'error_code':error_code(contender),
          'minted_replacement_expected':(not is_error(contender)) and contender_id not in (None,held),
          'reused_held_session':contender_id==held,
        }
        rename_b=call(result,b,'session/rename',{'request':{'sessionId':held,'title':'cross process rename attempt'}},timeout=20)
        result['checks']['cross_process_rename_while_writer_held']=rename_b
        result['checks']['cross_process_rename_assessment']={'error_code':error_code(rename_b),'oracle_expected_error_code':'session/writer-held','succeeded':not is_error(rename_b)}
        rename_a=call(result,a,'session/rename',{'request':{'sessionId':held,'title':'owner rename'}},timeout=20)
        result['checks']['owner_rename']=rename_a
        # Record small filesystem facts, not payload content.
        session_root=TMP+'/profile-desktop/desktop-backend/sessions'
        files=[]
        for root,dirs,names in os.walk(session_root):
            for name in names:
                p=os.path.join(root,name)
                try: files.append({'path':os.path.relpath(p,session_root),'size':os.stat(p).st_size})
                except FileNotFoundError: pass
        result['checks']['session_files_while_owned']=files[:200]
        # Stop B gracefully, then kill A abruptly. Kernel flock must release even without close.
        if b: b.shutdown(graceful=True)
        if a: a.shutdown(graceful=False)
        result['checks']['host_a_killed_at']=utc()
        # Relaunch against the same profile. A blank prior session must be reclaimed, not duplicated.
        c=DesktopHost(TMP,'host-c'); c.start()
        result['checks']['launch_c']={'launched_at':c.launched_at,'ready_at':c.ready_at,'url':c.url}
        relaunch=call(result,c,'session/create',copy.deepcopy(req),timeout=20)
        result['checks']['relaunch_create_prior_blank']=relaunch
        result['checks']['relaunch_reclaim_assessment']={'returned_session_id':session_id(relaunch),'reused_prior_blank':session_id(relaunch)==held,'is_error':is_error(relaunch),'error_code':error_code(relaunch)}
        events=call(result,c,'session/events',{'request':{'address':{'kind':'session','sessionId':held},'maxMessages':100}},timeout=20)
        result['checks']['events_after_relaunch']=events
        text=json.dumps(events,sort_keys=True)
        result['checks']['events_assessment']={'owner_rename_occurrences':text.count('owner rename'),'cross_process_rename_occurrences':text.count('cross process rename attempt'),'turn_start_occurrences':text.count('turn/start')}
        # Projection-token alias probe: read the cold minted replacement before and
        # after reading the live held session. Equal numeric cold/live tokens must
        # not share one watermark cell; if they do, the held title appears on the
        # blank minted replacement after the held read advances the shared cell.
        if contender_id:
            minted_before=call(result,c,'session/projections',{'request':{'sessionId':contender_id}},timeout=20)
            result['checks']['minted_projection_before_held_read']=minted_before
            held_projection=call(result,c,'session/projections',{'request':{'sessionId':held}},timeout=20)
            result['checks']['held_projection_read']=held_projection
            minted_after=call(result,c,'session/projections',{'request':{'sessionId':contender_id}},timeout=20)
            result['checks']['minted_projection_after_held_read']=minted_after
            def projection_title(value):
                if isinstance(value,dict):
                    values=value.get('values')
                    if isinstance(values,dict): return values.get('title')
                return None
            def projection_seq(value):
                return value.get('asOfSeq') if isinstance(value,dict) else None
            result['checks']['projection_alias_assessment']={
              'minted_session_id':contender_id,
              'held_session_id':held,
              'minted_title_before':projection_title(minted_before),
              'held_title':projection_title(held_projection),
              'minted_title_after':projection_title(minted_after),
              'minted_asOfSeq_before':projection_seq(minted_before),
              'held_asOfSeq':projection_seq(held_projection),
              'minted_asOfSeq_after':projection_seq(minted_after),
              'alias_reproduced':projection_title(minted_after)==projection_title(held_projection) and projection_title(held_projection) is not None,
            }
        listing=call(result,c,'session/list',{'_request':{}},timeout=20)
        result['checks']['session_list_after_relaunch']=listing
        ids=[]
        if isinstance(listing,dict):
            for item in listing.get('items',[]):
                if isinstance(item,dict) and item.get('sessionId'): ids.append(item.get('sessionId'))
        result['checks']['session_list_assessment']={'held_occurrences':ids.count(held),'ids_containing_suffix':[x for x in ids if suffix in x]}
        result['status']='completed'
    except Exception as exc:
        result['status']='exception'; result['errors'].append(repr(exc))
    finally:
        for host in (c,b,a):
            try:
                if host: host.shutdown(graceful=True)
            except Exception: pass
        result['finished_at']=utc()
        jwrite('runtime-result.json',result)
        # Copy only small stderr logs into artifacts.
        for label in ('host-a','host-b','host-c'):
            src=os.path.join(TMP,label+'.stderr.log')
            if os.path.exists(src) and os.stat(src).st_size < 512*1024:
                shutil.copyfile(src,os.path.join(ART,label+'.stderr.log'))
        shutil.rmtree(TMP,ignore_errors=True)
        release_runtime_lock()
    return 0 if result.get('status')=='completed' else 1

if __name__=='__main__':
    sys.exit(main())
