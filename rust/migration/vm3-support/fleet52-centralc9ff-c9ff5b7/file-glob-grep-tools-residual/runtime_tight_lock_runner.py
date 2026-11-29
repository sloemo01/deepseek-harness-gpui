import os, time, subprocess, datetime, json, sys
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/file-glob-grep-tools-residual'
LOCK='/tmp/dsh52-runtime-lock'
end=time.time()+600
log=open(ART+'/runtime-lock-runner.log','a')
def stamp(): return datetime.datetime.now(datetime.timezone.utc).isoformat()
attempt=0
while time.time()<end:
    attempt+=1
    try:
        os.mkdir(LOCK)
    except FileExistsError:
        time.sleep(0.02)
        continue
    log.write(f'{stamp()} tight-attempt={attempt} mkdir-acquired spawning-probe\n'); log.flush()
    env=os.environ.copy(); env['DSH52_LOCK_PREACQUIRED']='1'
    with open(ART+'/runtime-probe.stdout.log','ab') as out, open(ART+'/runtime-probe.stderr.log','ab') as err:
        rc=subprocess.call(['python3',ART+'/runtime_probe.py'],env=env,stdout=out,stderr=err)
    log.write(f'{stamp()} tight-attempt={attempt} probe-exit={rc}\n'); log.flush(); log.close(); sys.exit(rc)
log.write(f'{stamp()} tight-timeout waiting for runtime lock\n'); log.close()
if not os.path.exists(ART+'/runtime-summary.json'):
    owner={}
    for n in ('owner','pid'):
        try: owner[n]=open(LOCK+'/'+n).read().strip()
        except Exception: pass
    with open(ART+'/runtime-summary.json','w') as f: json.dump({'status':'blocked','blocked_reason':'runtime lock continuously held by other fleet52 lanes','lock_owner':owner,'at':stamp()},f,indent=2)
sys.exit(3)
