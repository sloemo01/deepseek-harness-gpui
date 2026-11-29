#!/usr/bin/env python3
"""Seed isolated fleet42 Host workspaces/sessions through the fd-3 control protocol."""
import base64, json, os, shutil, socket, subprocess, sys, time, urllib.request
from pathlib import Path

BIN='/Users/devin/dsh-fleet42-runtime/dsh'
ROOT=Path('/tmp/dsh42-picker-seed')
RUNTIME=ROOT/'runtime'
PROJECT=ROOT/'project'
HOME=ROOT/'home'
LOG=ROOT/'host.log'
WSROOT=ROOT/'workspaces'

def reset():
    shutil.rmtree(ROOT, ignore_errors=True)
    for p in (RUNTIME, PROJECT, HOME, WSROOT):
        p.mkdir(parents=True, exist_ok=True)
    (RUNTIME/'package.json').write_text('{"name":"@deepseek-ai/dsh","version":"0.0.0","dependencies":{}}\n')
    (PROJECT/'package.json').write_text(json.dumps({'name':'dsh-profile-project','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
    (PROJECT/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (PROJECT/'cordis.patch.yml').write_text('[]\n')
    LOG.write_text('')

def control_pair():
    parent, child = socket.socketpair()
    if parent.fileno() == 3:
        moved = os.dup(parent.fileno())
        parent.close()
        parent = socket.socket(fileno=moved)
    if child.fileno() != 3:
        os.dup2(child.fileno(), 3)
        child.close()
    else:
        child.detach()
    os.set_inheritable(3, True)
    return parent, 3

def write_frame(sock, obj):
    sock.sendall(json.dumps(obj,separators=(',',':')).encode()+b'\n')

def rpc(url, cookie, method, args, rpcid):
    body=json.dumps({'type':'client-request','rpcId':rpcid,'method':method,'payload':{'args':args}},separators=(',',':')).encode()
    req=urllib.request.Request(url.rstrip('/')+'/api/'+method,data=body,headers={'Content-Type':'application/json','Cookie':cookie},method='POST')
    with urllib.request.urlopen(req,timeout=20) as response:
        return json.loads(response.read().decode())

def main():
    reset()
    parent, childfd = control_pair()
    env=os.environ.copy()
    env.update({
      'HOME':str(HOME), 'DSH_HOME':str(HOME),
      'DSH_DESKTOP_RUNTIME_DIR':str(RUNTIME),
      'DSH_DESKTOP_PROJECT_DIR':str(PROJECT),
      'DSH_PRIMARY_RUNTIME':str(RUNTIME/'runtime'/'primary-runtime'),
      'RUST_LOG':'info',
    })
    out=LOG.open('ab')
    proc=subprocess.Popen([BIN,'desktop-host',str(RUNTIME),str(PROJECT)],stdin=subprocess.DEVNULL,stdout=out,stderr=subprocess.STDOUT,cwd=str(PROJECT),env=env,pass_fds=(childfd,),start_new_session=True)
    os.close(childfd)
    reader=parent.makefile('rb', buffering=0)
    secret=base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip('=')
    cookie='dsh-desktop-session='+secret
    events=[]; url=None; authed=False
    deadline=time.time()+45
    try:
      while time.time()<deadline and url is None:
        line=reader.readline()
        if not line: raise RuntimeError('host control channel closed before ready; see '+str(LOG))
        try: event=json.loads(line)
        except Exception: continue
        events.append(event)
        if event.get('type')=='starting' and not authed:
          write_frame(parent,{'type':'desktop-auth','secret':secret}); authed=True
        if event.get('type')=='ready': url=event['url']
        if event.get('type')=='fatal': raise RuntimeError('host fatal: '+json.dumps(event))
      if url is None: raise RuntimeError('host did not become ready in 45s; see '+str(LOG))
      results={'url':url,'events':events,'rpc':{},'workspaces':[]}
      specs=[
        ('alpha','Alpha'),('beta','Beta'),('gamma','Gamma'),('delta','Delta'),
        ('epsilon','Epsilon'),('zeta','Zeta'),('one-shared','Shared'),('two-shared','Shared')
      ]
      paths={
        'one-shared': WSROOT/'one'/'a'/'Shared',
        'two-shared': WSROOT/'two'/'a'/'Shared',
      }
      for key,title in specs:
        path=paths.get(key, WSROOT/title)
        path.mkdir(parents=True, exist_ok=True)
        res=rpc(url,cookie,'workspace/create',{'request':{'path':str(path)}},'seed-workspace-'+key)
        results['rpc']['workspace/create-'+key]=res
        ws=res['result']['value']['workspace']
        results['workspaces'].append({'key':key,'workspaceId':ws['workspaceId'],'path':str(path),'title':ws.get('title')})
      alpha=results['workspaces'][0]['workspaceId']
      s1=rpc(url,cookie,'session/create',{'request':{'workspaceId':alpha,'sessionId':'picker-blank-session'}},'seed-session-alpha')
      results['rpc']['session/create-alpha']=s1
      results['activeSessionId']=s1['result']['value']['sessionId']
      print(json.dumps(results,indent=2,sort_keys=True))
      write_frame(parent,{'type':'shutdown'})
      end=time.time()+15
      while time.time()<end and proc.poll() is None: time.sleep(.2)
      if proc.poll() is None: proc.terminate()
      proc.wait(timeout=5)
      return 0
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
