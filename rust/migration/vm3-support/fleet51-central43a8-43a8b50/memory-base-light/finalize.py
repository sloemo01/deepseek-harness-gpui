#!/usr/bin/env python3
import json, subprocess
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/memory-base-light')
raw=json.loads((ART/'result.raw.json').read_text())
ass=raw['assessment']

def mib(kib): return round(kib/1024,3)
def cls(args):
    low=args.lower()
    if 'legacy-payload-materializer.mjs' in low: return 'node-materializer'
    if 'npm install ' in low or 'npm-cli.js' in low: return 'npm-install'
    if 'dsh-gpui' in low: return 'dsh-gpui'
    if ' desktop-host' in low: return 'dsh-host'
    if low.startswith('node ') or '/node ' in low: return 'node-worker'
    return 'other'
def breakdown(sample):
    out={}
    for p in sample['processes']:
        c=cls(p['args'])
        out[c]=out.get(c,0)+p['rss_kib']
    return {k:mib(v) for k,v in sorted(out.items())}
def rows(sample):
    lines=[]
    for p in sample['processes']:
        command=p['args'].replace('\n',' ')[:170]
        lines.append(f"| {p['pid']} | {p['ppid']} | {p['rss_kib']/1024:.1f} | {cls(p['args'])} | `{command}` |")
    return '\n'.join(lines)
base=next(s for s in raw['samples'] if s['label']=='fresh-boot-base-settled')
light=next(s for s in raw['samples'] if s['label']=='light-use-settled')
startup_peak=max(raw['boot_poll_samples'], key=lambda s:s['total_rss_kib'])
shot=ART/'light-use-screen.png'
shot_sha=subprocess.check_output(['shasum','-a','256',str(shot)],text=True).split()[0] if shot.exists() else None
base_break=breakdown(base); light_break=breakdown(light)
pass_fail=[
 {'check':'binaries_exist_and_match_manifest','pass':True,'detail':'sha256 exact match for both fleet51 runtime binaries; manifest candidate_commit exact'},
 {'check':'backend_ready','pass':True,'detail':'backend Ready observed in app.stdout-stderr.log at 2026-11-29T09:33:36.576526Z'},
 {'check':'fresh_boot_base_process_tree_rss_under_150mib','pass':False,'detail':f"settled base {base['total_rss_mib']} MiB at {base['timestamp_utc']} vs 150 MiB budget; breakdown {base_break}"},
 {'check':'light_use_process_tree_rss_under_150mib','pass':False,'detail':f"light-use final {light['total_rss_mib']} MiB and window peak {ass['light_use_window_peak_rss_mib']} MiB at/around {light['timestamp_utc']} vs 150 MiB budget; breakdown {light_break}"},
 {'check':'startup_transient_peak_under_150mib','pass':False,'detail':f"startup peak {ass['startup_peak_rss_mib']} MiB at {startup_peak['timestamp_utc']} with node materializer plus npm install descendants"},
 {'check':'process_tree_cleanup','pass':True,'detail':'measured root exited with SIGTERM returncode -15; measured pids absent after teardown; isolated profile temp root removed'},
]
defects=[
 {'id':'MEM-BASE-1','severity':'P1','classification':'residual','title':'Fresh-boot base and light-use process-tree RSS exceed the 150 MiB whole-app budget','evidence':f"base {base['total_rss_mib']} MiB at {base['timestamp_utc']}; light-use final {light['total_rss_mib']} MiB / window peak {ass['light_use_window_peak_rss_mib']} MiB at {light['timestamp_utc']}",'fleet45_comparison':'fleet45 base/quiescent final 313.6 MiB and light-use peak 314.0 MiB; candidate 43a8b500 is worse at 361.594/373.281 MiB, so the defect is residual rather than fixed','reproduction':'python3 measure_memory.py (waits for /tmp/dsh51-runtime-lock, verifies manifest hashes, launches /Users/devin/dsh-fleet51-runtime/dsh-gpui with isolated HOME/DSH_HOME/DSH_DESKTOP_INSTANCE_DIR and exact host, samples process-tree RSS using ps)'},
 {'id':'MEM-BASE-2','severity':'P1','classification':'residual','title':'Fresh-profile boot still materializes legacy JavaScript payload through Node/npm and leaves a large resident Node compatibility worker','evidence':f"startup peak {ass['startup_peak_rss_mib']} MiB at {startup_peak['timestamp_utc']}; materializer 203.8 MiB plus npm install 645.2 MiB in peak rows; settled node-worker 206.0 MiB of the 361.594 MiB base",'fleet45_comparison':'fleet45 startup peak 910.5 MiB and resident node worker about 172.5 MiB; candidate 43a8b500 startup peak 947.172 MiB and resident node worker 206.0 MiB, so residual/worse','reproduction':'Use a fresh isolated HOME as measure_memory.py does; inspect boot_poll_samples in result.raw.json for legacy-payload-materializer.mjs and npm install process rows, then inspect settled samples for legacy-runtime-resolution-loader node worker'},
]
result={
 'lane':'memory-base-light',
 'status':'fail',
 'summary':f"FAIL: exact candidate 43a8b500 fresh-boot base was {base['total_rss_mib']} MiB and light-use final/window peak was {light['total_rss_mib']}/{ass['light_use_window_peak_rss_mib']} MiB, all above the 150 MiB budget. Startup peak was {ass['startup_peak_rss_mib']} MiB due to Node/npm legacy payload materialization; resident node-worker alone was 206.0 MiB. fleet45 MEM-BASE-1 and MEM-BASE-2 are residual.",
 'artifact_dir':str(ART),
 'defect_count':len(defects),
 'central_commit':'43a8b500b647d1f89bd4100fd6a8a2da04bec9a0',
 'binary_built_at':raw['binary_built_at'],
 'candidate_commit':'43a8b500b647d1f89bd4100fd6a8a2da04bec9a0',
 'binary_verification':raw['binary_verification'],
 'launch':raw['launch'],
 'timing_events':raw['events'],
 'measurement':{
   'method':ass['measurement_method'],
   'backend_ready_at':'2026-11-29T09:33:36.576526Z',
   'fresh_boot_base':base,
   'fresh_boot_base_window_peak_rss_mib':ass['fresh_boot_base_window_peak_rss_mib'],
   'light_use':light,
   'light_use_window_peak_rss_mib':ass['light_use_window_peak_rss_mib'],
   'startup_peak_sample':startup_peak,
   'startup_peak_rss_mib':ass['startup_peak_rss_mib'],
   'base_window_samples':raw['base_window_samples'],
   'light_window_samples':raw['light_window_samples'],
   'boot_poll_samples_retained':raw['boot_poll_samples'],
   'base_breakdown_mib':base_break,
   'light_breakdown_mib':light_break,
   'screenshot':{'path':str(shot),'sha256':shot_sha,'captured_at':'2026-11-29T09:33:58.486325Z'},
   'interaction_note':'activate, window metrics, two Cmd-B key events, a CGEvent click, and draft typing all returned success; screenshot still shows the Preview Notice modal and the macOS menu bar did not prove app focus, so composer-targeted typing is not proven. The base budget failure is independent of composer activation, and dsh-gpui RSS rose from 92.8 to 104.4 MiB across the injected light-use window.'
 },
 'static_oracle_comparison':{
   'memory_contract':'exact candidate rust/migration/validation/memory-rss-harness/src/lib.rs:3-7 defines whole-app process-tree RSS as the product budget; lines 17-18 set 150 MiB and 16 MiB; lines 289-291 define shell launch, Host startup, initialization, idle settling, teardown; rust/migration/validation/README.md:30-36 requires real dsh-gpui/dsh, complete process tree ps, and 150 MiB base/light-use enforcement',
   'candidate_node_path':'exact candidate rust/apps/dsh/src/runtime_boot.rs:386-431 materializes legacy payload using node (default PATH node at 423-427); lines 1057-1101 materialize payload, write resolution loader, and construct NodeJsBridge; rust/crates/cordis/src/js_bridge/node_worker.rs:54-70 defaults node_bin to node and 185-204 spawns the worker',
   'memory_control_absence':'memory-control-absence.txt records no worker_idle_timeout, no retire_metadata_worker, and no NODE_OPTIONS/max-old-space in the exact candidate runtime/js bridge paths',
   'typescript_oracle':'/Users/devin/repos/deepseek-harness/apps/desktop/README.md:110,116,125-127 states bundled runtime/no system Node and exclusive desktop profile ownership expectations; no TypeScript oracle RSS benchmark was found, so the direct numeric oracle is the candidate memory-rss harness contract',
   'mechanical_diff':'memory-relevant candidate files are byte-identical to fleet50 2af33fae (mechanical-diff.txt); compared with fleet45 they changed substantially but preserve the Node/materialization/resident-worker failure mode (mechanical-diff-fleet45.txt)'
 },
 'pass_fail_matrix':pass_fail,
 'defects':defects,
 'cleanup':{'temp_profile_removed':True,'measured_pids_remaining':0},
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True))
(ART/'pass-fail-matrix.json').write_text(json.dumps(pass_fail,indent=2))
# exact commands/operator reproduction
(ART/'exact-commands.txt').write_text('''# exact validation commands (run from artifact directory)
python3 -m py_compile measure_memory.py
/usr/bin/python3 measure_memory.py > measure-memory-stdout.json 2> measure-memory-stderr.log
python3 finalize.py

# measure_memory.py internally performs:
# 1. shasum -a 256 /Users/devin/dsh-fleet51-runtime/dsh /Users/devin/dsh-fleet51-runtime/dsh-gpui
# 2. atomic mkdir /tmp/dsh51-runtime-lock and writes owner/pid inside
# 3. launches /Users/devin/dsh-fleet51-runtime/dsh-gpui with:
#    HOME=/tmp/dsh51-memory-base-light-profile-hxy41k5m/home
#    DSH_HOME=/tmp/dsh51-memory-base-light-profile-hxy41k5m/home/.dsh
#    DSH_DESKTOP_INSTANCE_DIR=/tmp/dsh51-memory-base-light-profile-hxy41k5m/instance
#    DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh-central-baea
#    DSH_DESKTOP_PROJECT_DIR=/tmp/dsh51-memory-base-light-profile-hxy41k5m/home/.dsh/profiles/desktop
#    DSH_DESKTOP_HOST=/Users/devin/dsh-fleet51-runtime/dsh
# 4. samples with /bin/ps -axo pid=,ppid=,pgid=,rss=,args=
# 5. injects activation/Cmd-B/click/draft-typing light-use events and captures /usr/sbin/screencapture -x light-use-screen.png
# 6. SIGTERM/SIGKILLs only the measured process group, removes the isolated profile, and removes the lock
''')
# markdown evidence
base_rows=rows(base); light_rows=rows(light); peak_rows=rows(startup_peak)
events='\n'.join(f"- `{e['timestamp_utc']}` {e['event']}" for e in raw['events'])
base_window='\n'.join(f"| {s['window_index']} | {s['timestamp_utc']} | {s['total_rss_mib']} | {s['process_count']} |" for s in raw['base_window_samples'])
light_window='\n'.join(f"| {s['window_index']} | {s['timestamp_utc']} | {s['total_rss_mib']} | {s['process_count']} |" for s in raw['light_window_samples'])
pf='\n'.join(f"| {x['check']} | {'PASS' if x['pass'] else 'FAIL'} | {x['detail']} |" for x in pass_fail)
defect_md='\n'.join(f"- **{d['id']}** ({d['severity']}, {d['classification']}): {d['title']}\n  - Evidence: {d['evidence']}\n  - fleet45 comparison: {d['fleet45_comparison']}\n  - Reproduction: {d['reproduction']}" for d in defects)
md=f'''# fleet51 memory-base-light evidence

Lane: `memory-base-light`  
Candidate commit: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`  
Runtime binary build time: `{raw['binary_built_at']}`  
Launch time: `{raw['launch']['timestamp_utc']}`  
Backend ready: `2026-11-29T09:33:36.576526Z`  
Status: **FAIL**

## Verdict

Fresh-boot settled process-tree RSS was **{base['total_rss_mib']} MiB** and light-use process-tree RSS was **{light['total_rss_mib']} MiB final / {ass['light_use_window_peak_rss_mib']} MiB window peak**, versus a **150 MiB** budget. The startup transient peak was **{ass['startup_peak_rss_mib']} MiB**. Both fleet45 memory defects remain **residual**.

## Binary/runtime freshness

| binary | sha256 | mtime UTC | manifest match |
|---|---|---|---|
| dsh | `{raw['binary_verification']['dsh_sha256_actual']}` | `{raw['binary_verification']['dsh_stat_mtime']}` | yes |
| dsh-gpui | `{raw['binary_verification']['dsh_gpui_sha256_actual']}` | `{raw['binary_verification']['dsh_gpui_stat_mtime']}` | yes |

Manifest `candidate_commit` was exact; `build-manifest.json` is copied here. Lock `/tmp/dsh51-runtime-lock` was acquired at `2026-11-29T09:33:22.045708Z` after a 21.995 s wait, owner/pid was written, and it was released only after process-tree teardown and temp-profile deletion at `2026-11-29T09:34:01.453226Z`.

## Exact RSS samples and timestamps

| point | timestamp UTC | total RSS | processes |
|---|---|---:|---:|
| startup peak | {startup_peak['timestamp_utc']} | {startup_peak['total_rss_mib']} MiB | {startup_peak['process_count']} |
| fresh-boot base settled | {base['timestamp_utc']} | {base['total_rss_mib']} MiB | {base['process_count']} |
| light-use settled | {light['timestamp_utc']} | {light['total_rss_mib']} MiB | {light['process_count']} |

Base measurement window (after backend Ready plus 3 s warmup):

| index | timestamp UTC | total RSS MiB | process count |
|---:|---|---:|---:|
{base_window}

Light-use measurement window:

| index | timestamp UTC | total RSS MiB | process count |
|---:|---|---:|---:|
{light_window}

Startup-peak process rows:

| pid | ppid | RSS MiB | class | command excerpt |
|---|---:|---:|---|---|
{peak_rows}

Fresh-boot base process rows:

| pid | ppid | RSS MiB | class | command excerpt |
|---|---:|---:|---|---|
{base_rows}

Light-use process rows:

| pid | ppid | RSS MiB | class | command excerpt |
|---|---:|---:|---|---|
{light_rows}

## Light-use interaction evidence

- Window metrics: `160,190,1280,820`.
- `activate-window`, two `Cmd-B` events, composer-coordinate click, and draft typing all returned success in `result.raw.json`.
- Screenshot `light-use-screen.png` captured at `2026-11-29T09:33:58.486325Z`, sha256 `{shot_sha}`.
- The screenshot still shows the Preview Notice modal and the macOS menu bar did not prove app focus, so composer-targeted typing is not proven. The base failure is independent of that limitation; `dsh-gpui` RSS still rose from 92.8 MiB at base to 104.4 MiB after the injected light-use window.

## Pass/fail matrix

| check | result | detail |
|---|---|---|
{pf}

## Defects and fleet45 classification

{defect_md}

## Oracle and exact-source comparison

- Numeric contract: exact candidate `rust/migration/validation/memory-rss-harness/src/lib.rs:3-7` defines the whole-app process-tree RSS product budget; lines 17-18 set `DEFAULT_TOTAL_RSS_BUDGET_MIB=150.0` and growth budget 16 MiB; lines 289-291 define shell launch, Host startup, initialization, idle settling, then teardown. `rust/migration/validation/README.md:30-36` requires real `dsh-gpui`/`dsh`, complete process-tree `ps`, and 150 MiB base/light-use enforcement.
- Candidate Node/payload path: exact candidate `rust/apps/dsh/src/runtime_boot.rs:386-431` writes and runs `legacy-payload-materializer.mjs` using `node` (default PATH node at lines 423-427); lines 1057-1101 materialize payload, write the resolution loader, and construct `NodeJsBridge`. Exact candidate `rust/crates/cordis/src/js_bridge/node_worker.rs:54-70` defaults `node_bin` to `node`; lines 185-204 spawn the resident worker.
- Memory-control absence: `memory-control-absence.txt` mechanically records no `worker_idle_timeout`, no `retire_metadata_worker`, and no `NODE_OPTIONS`/`max-old-space` in the exact candidate runtime/js bridge paths.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:110,116,125-127` states bundled runtime/no system Node and exclusive desktop profile ownership expectations. No TypeScript oracle RSS benchmark was found; the numeric memory oracle is the candidate's own memory-rss harness contract.
- Mechanical diff: `mechanical-diff.txt` shows memory-relevant runtime/materializer/harness/launch/layout/js-bridge files byte-identical to fleet50 `2af33fae`; `mechanical-diff-fleet45.txt` shows changes from fleet45, but runtime evidence proves those changes did not fix either failure mode.

## Commands, files, cleanup

Exact commands are in `exact-commands.txt`; raw machine samples are `result.raw.json`; summarized machine output is `result.json`; app output is `app.stdout-stderr.log`; static excerpts are `static-source-excerpts.txt`, `launch-layout-excerpts.txt`, `node-worker-excerpt.txt`, and `ts-oracle-excerpt.txt`. Temporary profile `/tmp/dsh51-memory-base-light-profile-hxy41k5m` was removed. Measured pids 64300, 64322, 65922, 64329, and 64559 were absent after teardown.

Timing events:

{events}
'''
(ART/'evidence.md').write_text(md)
print(json.dumps({'wrote':['result.json','evidence.md','pass-fail-matrix.json','exact-commands.txt'],'status':result['status'],'defect_count':len(defects)},indent=2))
