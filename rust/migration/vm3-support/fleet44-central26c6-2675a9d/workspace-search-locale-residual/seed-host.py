#!/usr/bin/env python3
"""Seed an isolated fleet44 desktop Host with one workspace/session and search fixture files."""
import base64, json, os, shutil, socket, subprocess, sys, time, urllib.request
from pathlib import Path
BIN='/Users/devin/dsh-fleet44-runtime/dsh'
ROOT=Path('/tmp/dsh44-wsl-runtime')
RUNTIME=ROOT/'runtime'; PROJECT=ROOT/'project'; HOME=ROOT/'home'; WORKSPACE=ROOT/'workspace-target'; LOG=ROOT/'host.log'
def reset():
    shutil.rmtree(ROOT, ignore_errors=True)
    for p in (RUNTIME,PROJECT,HOME,WORKSPACE): p.mkdir(parents=True,exist_ok=True)
    (RUNTIME/'package.json').write_text('{"name":"@deepseek-ai/dsh","version":"0.0.0","dependencies":{}}\n')
    (PROJECT/'package.json').write_text(json.dumps({'name':'dsh-profile-project','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
    (PROJECT/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (PROJECT/'cordis.patch.yml').write_text('[]\n')
    fixtures={
      'alpha.txt':'alpha\n', 'README.md':'readme\n', '空文件.txt':'cjk\n', 'éclair.txt':'accent\n',
      '.hiddenmatch.txt':'hidden\n', 'nested/inner/空 target.txt':'nested cjk\n',
      'nested/inner/beta.rs':'fn beta() {}\n', 'node_modules/excluded.txt':'excluded\n',
    }
    for name,data in fixtures.items():
        path=WORKSPACE/name; path.parent.mkdir(parents=True,exist_ok=True); path.write_text(data)
    LOG.write_text('')
def control_pair():
    parent,child=socket.socketpair()
    if parent.fileno()==3:
        moved=os.dup(parent.fileno()); parent.close(); parent=socket.socket(fileno=moved)
    if child.fileno()!=3: os.dup2(child.fileno(),3); child.close()
    else: child.detach()
    os.set_inheritable(3,True); return parent,3
def write_frame(sock,obj): sock.sendall(json.dumps(obj,separators=(',',':')).encode()+b'\n')
def rpc(url,cookie,method,args,rpcid):
    body=json.dumps({'type':'client-request','rpcId':rpcid,'method':method,'payload':{'args':args}},separators=(',',':')).encode()
    req=urllib.request.Request(url.rstrip('/')+'/api/'+method,data=body,headers={'Content-Type':'application/json','Cookie':cookie},method='POST')
    with urllib.request.urlopen(req,timeout=20) as response: return json.loads(response.read().decode())
def main():
    reset(); parent,childfd=control_pair(); env=os.environ.copy()
    env.update({'HOME':str(HOME),'DSH_HOME':str(HOME),'DSH_DESKTOP_RUNTIME_DIR':str(RUNTIME),'DSH_DESKTOP_PROJECT_DIR':str(PROJECT),'DSH_PRIMARY_RUNTIME':str(RUNTIME/'runtime'/'primary-runtime'),'RUST_LOG':'info'})
    out=LOG.open('ab')
    proc=subprocess.Popen([BIN,'desktop-host',str(RUNTIME),str(PROJECT)],stdin=subprocess.DEVNULL,stdout=out,stderr=subprocess.STDOUT,cwd=str(PROJECT),env=env,pass_fds=(childfd,),start_new_session=True)
    os.close(childfd); reader=parent.makefile('rb',buffering=0)
    secret=base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip('='); cookie='dsh-desktop-session='+secret
    events=[]; url=None; authed=False; deadline=time.time()+45
    try:
      while time.time()<deadline and url is None:
        line=reader.readline()
        if not line: raise RuntimeError('host control channel closed before ready; see '+str(LOG))
        try: event=json.loads(line)
        except Exception: continue
        events.append(event)
        if event.get('type')=='starting' and not authed: write_frame(parent,{'type':'desktop-auth','secret':secret}); authed=True
        if event.get('type')=='ready': url=event['url']
        if event.get('type')=='fatal': raise RuntimeError('host fatal: '+json.dumps(event))
      if url is None: raise RuntimeError('host did not become ready in 45s; see '+str(LOG))
      results={'url':url,'events':events,'rpc':{}}
      ws=rpc(url,cookie,'workspace/create',{'request':{'path':str(WORKSPACE)}},'seed-workspace'); results['rpc']['workspace/create']=ws
      wid=ws['result']['value']['workspace']['workspaceId']
      s1=rpc(url,cookie,'session/create',{'request':{'workspaceId':wid,'sessionId':'wsl-validation-session'}},'seed-session-1'); results['rpc']['session/create-1']=s1
      rn=rpc(url,cookie,'session/rename',{'request':{'sessionId':'wsl-validation-session','title':'Workspace search validation'}},'seed-rename-1'); results['rpc']['session/rename-1']=rn
      results['workspaceId']=wid; results['sessionIds']=['wsl-validation-session']; results['workspace']=str(WORKSPACE)
      print(json.dumps(results,indent=2,sort_keys=True))
      write_frame(parent,{'type':'shutdown'}); end=time.time()+15
      while time.time()<end and proc.poll() is None: time.sleep(.2)
      if proc.poll() is None: proc.terminate()
      proc.wait(timeout=5); return 0
    except Exception as e:
      print('ERROR:',e,file=sys.stderr)
      try: write_frame(parent,{'type':'shutdown'})
      except Exception: pass
      try: proc.terminate()
      except Exception: pass
      return 1
    finally:
      try: parent.close()
      except Exception: pass
      out.close()
if __name__=='__main__': raise SystemExit(main())
