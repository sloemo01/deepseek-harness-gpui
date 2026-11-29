#!/usr/bin/env python3
"""fleet46 memory/payload/node attribution measurement. Evidence-only; no source edits."""
import argparse, json, os, re, signal, subprocess, sys, time
from datetime import datetime, timezone
from pathlib import Path

def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

def shasum(path):
    return subprocess.check_output(['shasum','-a','256',path], text=True).split()[0]

def ps_table():
    out = subprocess.check_output(['/bin/ps','-axo','pid=,ppid=,rss=,args='], text=True, errors='replace')
    rows = {}
    pat = re.compile(r'^\s*(\d+)\s+(\d+)\s+(\d+)\s+(.*)$')
    for line in out.splitlines():
        m = pat.match(line)
        if m:
            pid,ppid,rss,args = m.groups()
            rows[int(pid)] = {'pid':int(pid),'ppid':int(ppid),'rss_kb':int(rss),'args':args}
    return rows

def tree_rows(root):
    table = ps_table()
    children = {}
    for row in table.values():
        children.setdefault(row['ppid'], []).append(row['pid'])
    result=[]; stack=[root]; seen=set()
    while stack:
        pid=stack.pop()
        if pid in seen or pid not in table: continue
        seen.add(pid); result.append(table[pid])
        stack.extend(children.get(pid, []))
    return result

def classify(args):
    low=args.lower()
    if 'legacy-payload-materializer.mjs' in low: return 'node-materializer'
    if 'npm-cli.js' in low or re.search(r'(^|\s)npm(\s|$)', low): return 'npm-install'
    if 'dsh-gpui' in low: return 'dsh-gpui'
    if ' desktop-host' in low or re.search(r'(^|/)dsh\s', low): return 'dsh-host'
    if re.search(r'(^|/)node(\s|$)', low) or low.startswith('node '): return 'node-worker'
    return 'other'

def dir_stats(root):
    root=Path(root)
    stats={}
    if not root.exists(): return stats
    def scan(path):
        total=0; files=0
        for base, dirs, names in os.walk(path, followlinks=False):
            for name in names:
                p=Path(base)/name
                try:
                    st=p.lstat(); total += st.st_size; files += 1
                except OSError: pass
        return {'bytes':total,'files':files}
    stats['total']=scan(root)
    for child in sorted(root.iterdir()) if root.exists() else []:
        if child.is_dir(): stats[child.name]=scan(child)
    payload=root/'legacy-plugin-payload'
    if payload.exists():
        for child in sorted(payload.iterdir()):
            if child.is_dir(): stats['legacy-plugin-payload/'+child.name]=scan(child)
    return stats

def read_materializer_config(home):
    path=Path(home)/'legacy-plugin-payload'/'legacy-payload-materializer.config.json'
    if not path.exists(): return None
    try:
        data=json.loads(path.read_text())
        entries=data.get('entries',[])
        return {'path':str(path),'sourceRoot':data.get('sourceRoot'),'entry_count':len(entries),'entries':entries,
                'installationPackage':data.get('installationPackage')}
    except Exception as e:
        return {'path':str(path),'error':str(e)}

def read_payload_report(home):
    payload=Path(home)/'legacy-plugin-payload'
    reports=list(payload.glob('*/.dsh-payload-complete.json')) if payload.exists() else []
    if not reports: return None
    report_path=max(reports, key=lambda p:p.stat().st_mtime)
    try:
        data=json.loads(report_path.read_text())
        return {'path':str(report_path),'key':data.get('key'),'package_count':len(data.get('packages',[])),
                'scannedFiles':data.get('scannedFiles'),'compiledFiles':data.get('compiledFiles'),
                'externals_count':len(data.get('externals',{})),'missing_count':len(data.get('missing',[])),
                'external_names':sorted(data.get('externals',{}))[:200],
                'workspace_package_names':sorted(p.get('name','') for p in data.get('packages',[]) if str(p.get('name','')).startswith('@deepseek-ai/'))}
    except Exception as e:
        return {'path':str(report_path),'error':str(e)}

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument('--shell', required=True)
    ap.add_argument('--artifact', required=True)
    ap.add_argument('--isolated', required=True)
    ap.add_argument('--duration', type=float, default=105)
    ap.add_argument('--interval', type=float, default=1.0)
    args=ap.parse_args()
    art=Path(args.artifact); iso=Path(args.isolated)
    home=iso/'dsh-home'; os_home=iso/'os-home'; inst=iso/'instance'
    for p in [home,os_home,inst]: p.mkdir(parents=True, exist_ok=True)
    env=os.environ.copy()
    env.update({'HOME':str(os_home),'DSH_HOME':str(home),'DSH_DESKTOP_INSTANCE_DIR':str(inst),
                'DSH_REPORT_JS_RESIDENCY':'1','RUST_LOG':'info'})
    # Avoid user npm cache/config influence while keeping PATH/system tools exactly as the runtime requires them.
    env['NPM_CONFIG_CACHE']=str(iso/'npm-cache')
    launch_at=utc(); t0=time.monotonic()
    stdout=open(art/'gpui-stdout.log','wb')
    proc=subprocess.Popen([args.shell], cwd='/tmp', env=env, stdout=stdout, stderr=subprocess.STDOUT, start_new_session=True)
    meta={'launch_at':launch_at,'shell_pid':proc.pid,'shell':args.shell,'shell_sha256':shasum(args.shell),
          'isolated_root':str(iso),'env':{'HOME':str(os_home),'DSH_HOME':str(home),'DSH_DESKTOP_INSTANCE_DIR':str(inst),'NPM_CONFIG_CACHE':str(iso/'npm-cache'),'DSH_REPORT_JS_RESIDENCY':'1'}}
    (art/'launch-meta.json').write_text(json.dumps(meta,indent=2))
    samples_path=art/'rss-samples.jsonl'
    seen={}
    screenshot_done=False
    with samples_path.open('w') as out:
        while time.monotonic()-t0 < args.duration and proc.poll() is None:
            rows=tree_rows(proc.pid)
            now=utc(); elapsed=int((time.monotonic()-t0)*1000)
            total=sum(r['rss_kb'] for r in rows)
            processes=[]
            for r in rows:
                cls=classify(r['args'])
                if r['pid'] not in seen:
                    seen[r['pid']]={'pid':r['pid'],'first_seen':now,'ppid':r['ppid'],'class':cls,'args':r['args'][:6000]}
                processes.append({'pid':r['pid'],'ppid':r['ppid'],'rss_kb':r['rss_kb'],'class':cls})
            rec={'ts':now,'elapsed_ms':elapsed,'total_rss_kb':total,'processes':processes}
            out.write(json.dumps(rec,separators=(',',':'))+'\n'); out.flush()
            if not screenshot_done and elapsed>35000:
                try:
                    subprocess.run(['screencapture','-x',str(art/'screenshot-boot.png')], timeout=5, check=False)
                    meta['screenshot_at']=utc()
                    (art/'launch-meta.json').write_text(json.dumps(meta,indent=2))
                except Exception: pass
                screenshot_done=True
            time.sleep(args.interval)
    measure_end=utc()
    # Stop the shell and then verify every observed tree pid exits; kill leftovers only after a grace period.
    term_at=utc()
    try: proc.terminate()
    except ProcessLookupError: pass
    deadline=time.monotonic()+12
    while time.monotonic()<deadline:
        alive=[]
        for pid,info in seen.items():
            try: os.kill(pid,0); alive.append(pid)
            except (ProcessLookupError,PermissionError): pass
        if not alive: break
        time.sleep(.25)
    alive=[]
    for pid in seen:
        try: os.kill(pid,0); alive.append(pid)
        except (ProcessLookupError,PermissionError): pass
    for pid in alive:
        try: os.kill(pid,signal.SIGKILL)
        except (ProcessLookupError,PermissionError): pass
    time.sleep(.5)
    final_alive=[]
    for pid in alive:
        try: os.kill(pid,0); final_alive.append(pid)
        except (ProcessLookupError,PermissionError): pass
    stdout.close()
    cleanup={'terminate_at':term_at,'pids_signaled_after_grace':alive,'remaining_after_cleanup':final_alive,'shell_returncode':proc.poll()}
    # Payload/report inspection happens before the caller deletes the isolated tree.
    payload_summary={'dsh_home_stats':dir_stats(home),'isolated_root_stats':dir_stats(iso),'materializer_config':read_materializer_config(home),'report':read_payload_report(home)}
    (art/'payload-summary.json').write_text(json.dumps(payload_summary,indent=2))
    (art/'processes-seen.json').write_text(json.dumps(sorted(seen.values(), key=lambda x:x['pid']),indent=2))
    final={'measure_end_at':measure_end,'cleanup':cleanup,'sample_count':sum(1 for _ in open(samples_path))}
    meta.update(final); (art/'launch-meta.json').write_text(json.dumps(meta,indent=2))
    print(json.dumps({'shell_pid':proc.pid,'launch_at':launch_at,'measure_end_at':measure_end,'cleanup':cleanup,'payload_report':payload_summary.get('report')},indent=2))
if __name__=='__main__': main()
