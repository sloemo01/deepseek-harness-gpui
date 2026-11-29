#!/usr/bin/env python3
"""Spawn an isolated central-commit desktop Host through its fd-3 control protocol and seed workspace/session rows."""
import base64, json, os, shutil, socket, subprocess, sys, tempfile, time, urllib.request, urllib.error
from pathlib import Path

BIN='/Users/devin/dsh-fleet44-runtime/dsh'
ROOT=Path('/tmp/dsh44-wrows-seed')
RUNTIME=ROOT/'runtime'
PROJECT=ROOT/'project'
HOME=ROOT/'home'
WORKSPACE=ROOT/'workspace-target'
LOG=ROOT/'host.log'

def reset():
    shutil.rmtree(ROOT, ignore_errors=True)
    for p in (RUNTIME, PROJECT, HOME, WORKSPACE):
        p.mkdir(parents=True, exist_ok=True)
    (RUNTIME/'package.json').write_text('{"name":"@deepseek-ai/dsh","version":"0.0.0","dependencies":{}}\n')
    (PROJECT/'package.json').write_text(json.dumps({'name':'dsh-profile-project','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
    (PROJECT/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (PROJECT/'cordis.patch.yml').write_text('[]\n')
    LOG.write_text('')

def control_pair():
    parent, child = socket.socketpair()
    # Fresh Python normally allocates parent=3 child=4. Move the parent off fd3,
    # then duplicate the child end exactly where the Host protocol expects it.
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
    data=json.dumps(obj,separators=(',',':')).encode()+b'\n'
    sock.sendall(data)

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
      'HOME':str(HOME),
      'DSH_HOME':str(HOME),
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
        if not line:
          raise RuntimeError('host control channel closed before ready; see '+str(LOG))
        try: event=json.loads(line)
        except Exception: continue
        events.append(event)
        if event.get('type')=='starting' and not authed:
          write_frame(parent,{'type':'desktop-auth','secret':secret})
          authed=True
        if event.get('type')=='ready':
          url=event['url']
        if event.get('type')=='fatal':
          raise RuntimeError('host fatal: '+json.dumps(event))
      if url is None: raise RuntimeError('host did not become ready in 45s; see '+str(LOG))
      results={'url':url,'events':events,'rpc':{}}
      ack=rpc(url,cookie,'settings/mutate',{'ns':'ui-settings-general','ops':[{'op':'set','path':['welcomeNoticeVersion'],'value':'2026-09-28.1'}]},'seed-welcome-ack')
      results['rpc']['settings/mutate-welcome-ack']=ack
      ws=rpc(url,cookie,'workspace/create',{'request':{'path':str(WORKSPACE)}},'seed-workspace')
      results['rpc']['workspace/create']=ws
      wid=ws['result']['value']['workspace']['workspaceId']
      s1=rpc(url,cookie,'session/create',{'request':{'workspaceId':wid}},'seed-session-1')
      results['rpc']['session/create-1']=s1
      sid1=s1['result']['value']['sessionId']
      rn=rpc(url,cookie,'session/rename',{'request':{'sessionId':sid1,'title':'Workspace row geometry validation'}},'seed-rename-1')
      results['rpc']['session/rename-1']=rn
      # A deliberately offline prompt still admits the user message before the model turn fails;
      # that makes the row nonblank and exercises resting/trailing icon geometry without a credential.
      prompt=rpc(url,cookie,'session/prompt',{'request':{'requestId':'hslg-prompt-1','sessionId':sid1,'mode':'queue','content':[{'type':'text','text':'Reply with a short markdown table.'}]}},'seed-prompt-1')
      results['rpc']['session/prompt-1']=prompt
      time.sleep(4)
      s2=rpc(url,cookie,'session/create',{'request':{'workspaceId':wid,'sessionId':'hslg-blank-session'}},'seed-session-2')
      results['rpc']['session/create-2']=s2
      pin=rpc(url,cookie,'workspace/pinSession',{'request':{'sessionId':sid1}},'seed-pin-1')
      results['rpc']['workspace/pinSession-1']=pin
      results['workspaceId']=wid
      results['sessionIds']=[sid1,s2['result']['value']['sessionId']]
      print(json.dumps(results,indent=2,sort_keys=True))
      # graceful host shutdown
      write_frame(parent,{'type':'shutdown'})
      end=time.time()+15
      while time.time()<end and proc.poll() is None:
        time.sleep(.2)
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
