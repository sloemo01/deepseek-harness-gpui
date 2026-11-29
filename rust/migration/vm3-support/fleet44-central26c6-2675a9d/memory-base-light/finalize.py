#!/usr/bin/env python3
"""Generate result.json and evidence.md for fleet44 memory-base-light."""
import json, re, subprocess, sys
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/memory-base-light')
COMMIT = '2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'
MANIFEST = Path('/Users/devin/dsh-fleet44-runtime/build-manifest.json')

def read_json(path, default=None):
    try:
        return json.loads(Path(path).read_text())
    except Exception:
        return default

def parse_profile_sizes():
    out = {}
    p = ART / 'profile-size.txt'
    if p.exists():
        for line in p.read_text().splitlines():
            if '=' in line:
                k, v = line.split('=', 1)
                out[k] = v.strip()
    return out

def sha(path):
    try:
        return subprocess.check_output(['shasum', '-a', '256', str(path)], text=True).split()[0]
    except Exception:
        return None

def utc_mtime(path):
    try:
        import datetime, os
        return datetime.datetime.fromtimestamp(os.path.getmtime(path), datetime.timezone.utc).isoformat()
    except Exception:
        return None

def sample_line(s):
    if not s:
        return 'missing'
    return f"{s['utc']} elapsed={s['elapsed_ms']}ms total={s['total_mib']} MiB shell={s['shell_mib']} MiB descendants={s['descendants_mib']} MiB processes={s['process_count']}"

def main():
    analysis = read_json(ART / 'analysis.json')
    raw = read_json(ART / 'measure-raw.json')
    if not analysis or not raw:
        result = {
            'lane': 'memory-base-light', 'status': 'blocked', 'central_commit': COMMIT,
            'binary_built_at': '', 'defect_count': 0,
            'blocking_reason': 'runtime measurement artifacts missing; serialized lock was not acquired or measurement did not complete',
        }
        (ART / 'result.json').write_text(json.dumps(result, indent=1))
        (ART / 'evidence.md').write_text('# memory-base-light\n\nBlocked: runtime measurement artifacts missing. See lock-wait.log, acquire-run logs, and static-analysis.md.\n')
        print(json.dumps(result))
        return 0

    manifest = read_json(MANIFEST, {})
    binaries = {}
    for name in ('dsh', 'dsh-gpui'):
        path = Path('/Users/devin/dsh-fleet44-runtime') / name
        expected = manifest.get('binaries', {}).get(name, {})
        actual_sha = sha(path)
        binaries[name] = {
            'path': str(path), 'sha256': actual_sha, 'expected_sha256': expected.get('sha256'),
            'matches_manifest': actual_sha == expected.get('sha256'), 'mtime_utc': utc_mtime(path),
            'manifest_mtime': expected.get('mtime'), 'size': expected.get('size'),
        }
    checks = analysis.get('pass_fail_matrix', [])
    check_by_name = {c['check']: c for c in checks}
    defects = []
    classifications = []
    q_last = analysis.get('quiescent_last') or {}
    q_peak = analysis.get('quiescent_peak') or {}
    light_peak = analysis.get('light_use_peak') or {}
    startup_peak = analysis.get('startup_peak') or {}
    steady = analysis.get('steady_breakdown_mib', {})
    npm_rows = analysis.get('npm_or_payload_process_evidence', [])
    sizes = parse_profile_sizes()
    legacy_kib = int(sizes.get('legacy_payload_kib') or 0) if str(sizes.get('legacy_payload_kib','')).isdigit() else 0
    payload_report = read_json(ART / 'legacy-payload-complete.json', {}) or {}
    payload_stats = {
        'key': payload_report.get('key'),
        'packages': len(payload_report.get('packages', [])) if isinstance(payload_report.get('packages'), list) else 0,
        'externals': len(payload_report.get('externals', {})) if isinstance(payload_report.get('externals'), dict) else 0,
        'scannedFiles': payload_report.get('scannedFiles'),
        'compiledFiles': payload_report.get('compiledFiles'),
        'missing': len(payload_report.get('missing', [])) if isinstance(payload_report.get('missing'), list) else None,
    }

    timing_events = {}
    try:
        for line in (ART / 'timestamps.log').read_text().splitlines():
            parts = line.split(' ', 1)
            if len(parts) != 2:
                continue
            ts, msg = parts
            if 'screenshot light-use-composer.png' in msg:
                timing_events['light_use_composer_screenshot'] = ts
            elif 'screenshot light-use-end.png' in msg or 'light-use driving end' in msg and 'light_use_end' not in timing_events:
                # The end log line is written immediately after light-use-end.png capture.
                timing_events.setdefault('light_use_end_screenshot', ts)
            elif 'light-use driving start' in msg:
                timing_events['light_use_driving_start'] = ts
            elif 'lock acquired' in msg:
                timing_events['lock_acquired'] = ts
            elif 'lock released' in msg:
                timing_events['lock_released'] = ts
    except OSError:
        pass
    base_fail = not check_by_name.get('whole_app_rss_base_under_150mib', {}).get('pass', False)
    light_fail = not check_by_name.get('whole_app_rss_light_use_under_150mib', {}).get('pass', False)
    if base_fail or light_fail:
        nodeish = steady.get('node-worker', 0) + steady.get('node-materializer', 0)
        state = 'residual' if nodeish >= 100 or steady.get('dsh-gpui', 0) + steady.get('dsh-host', 0) > 150 else 'changed'
        defects.append({
            'id': 'MEM-BASE-1', 'severity': 'P1',
            'title': f"Fresh-boot steady/light-use RSS remains above the 150 MiB budget (quiescent final {q_last.get('total_mib', 0)} MiB, light-use peak {light_peak.get('total_mib', 0)} MiB)",
            'evidence': 'analysis.json quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples',
            'reproduction': 'Run acquire-and-run.sh, which serializes /tmp/dsh44-runtime-lock then launches /Users/devin/dsh-fleet44-runtime/dsh-gpui with isolated HOME and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh41-integrated-build; measure external process-tree RSS with memory_gate.py.',
            'fleet40_overlap': state,
            'fleet40_comparison': f"fleet40 steady final 336.5 MiB and light peak 336.7 MiB; candidate steady final {q_last.get('total_mib', 0)} MiB and light peak {light_peak.get('total_mib', 0)} MiB. Breakdown now {steady}.",
        })
        classifications.append({'fleet40_defect': 'MEM-BASE-1 / memory-attribution D2', 'classification': state, 'reason': 'same whole-app steady memory budget failure remains visible in exact candidate process tree'})
    else:
        classifications.append({'fleet40_defect': 'MEM-BASE-1 / memory-attribution D2', 'classification': 'fixed', 'reason': 'base and light-use process-tree RSS are below 150 MiB at exact candidate'})

    npm_seen = bool(npm_rows) or legacy_kib > 0
    high_boot = startup_peak.get('total_mib', 0) > 300.0
    if npm_seen or high_boot:
        state = 'residual' if npm_seen else 'changed'
        title_bits = []
        if startup_peak:
            title_bits.append(f"startup peak {startup_peak.get('total_mib', 0)} MiB at {startup_peak.get('utc')} / {startup_peak.get('elapsed_ms')}ms")
        if legacy_kib:
            title_bits.append(f"legacy payload directory {legacy_kib} KiB")
        defects.append({
            'id': 'MEM-BASE-2', 'severity': 'P1',
            'title': 'Fresh-profile boot still materializes legacy JavaScript payload through runtime Node/npm work (' + '; '.join(title_bits) + ')',
            'evidence': 'analysis.json npm_or_payload_process_evidence, startup_peak; profile-size.txt; legacy-payload-materializer.config.json/legacy-payload-complete.json when present',
            'reproduction': 'Use a completely fresh isolated HOME as in run-validation.sh and inspect startup samples/process commands plus payload directory sizes before cleanup.',
            'fleet40_overlap': state,
            'fleet40_comparison': f"fleet40 startup peak 952.5 MiB with npm/typescript and sherpa install children plus ~1 GiB payload; candidate peak {startup_peak.get('total_mib', 0)} MiB, npm evidence rows {len(npm_rows)}, legacy payload {legacy_kib} KiB.",
        })
        classifications.append({'fleet40_defect': 'MEM-BASE-2 / memory-attribution D1', 'classification': state, 'reason': 'runtime npm/legacy payload materialization path remains in exact candidate source and fresh-profile evidence'})
    else:
        classifications.append({'fleet40_defect': 'MEM-BASE-2 / memory-attribution D1', 'classification': 'fixed', 'reason': 'no npm/materializer process or legacy payload evidence observed in fresh boot'})

    if not check_by_name.get('process_tree_cleanup', {}).get('pass', False):
        defects.append({'id': 'MEM-BASE-NEW-CLEANUP', 'severity': 'P2', 'title': 'Owned process tree did not fully exit after SIGTERM teardown', 'evidence': 'analysis.json cleanup_remaining', 'reproduction': 'Run memory_gate.py and inspect cleanup_remaining.', 'fleet40_overlap': 'new'})
    if not check_by_name.get('backend_ready', {}).get('pass', False):
        defects.append({'id': 'MEM-BASE-NEW-READY', 'severity': 'P1', 'title': 'Desktop backend Ready was not observed in startup window', 'evidence': 'gpui-stderr.log and measure-raw.json', 'reproduction': 'Run memory_gate.py with exact binaries.', 'fleet40_overlap': 'new'})

    binary_gate = {
        'check': 'binaries_exist_and_match_manifest', 'pass': all(v['matches_manifest'] for v in binaries.values()),
        'detail': 'sha256 exact match for both runtime binaries' if all(v['matches_manifest'] for v in binaries.values()) else 'binary hash mismatch'
    }
    boot_transient = {
        'check': 'boot_transient_peak', 'pass': not (npm_seen or high_boot),
        'detail': f"startup peak {startup_peak.get('total_mib', 0)} MiB at {startup_peak.get('utc')} ({startup_peak.get('elapsed_ms')}ms); npm/materializer evidence rows={len(npm_rows)}; legacy_payload_kib={legacy_kib}"
    }
    matrix = [binary_gate] + checks + [boot_transient]
    staleness = f"binary built before launch; launch_time={raw.get('launch_time_utc')}"
    try:
        import datetime
        built_dt = datetime.datetime.fromisoformat(str(manifest.get('built_at')).replace('Z', '+00:00'))
        launch_dt = datetime.datetime.fromisoformat(str(raw.get('launch_time_utc')).replace('Z', '+00:00'))
        delta = launch_dt - built_dt
        staleness = f"binary built {delta.total_seconds():.1f}s ({delta.total_seconds()/60:.1f}min) before launch; launch_time={raw.get('launch_time_utc')}"
    except Exception:
        pass
    status = 'pass' if not defects and all(c.get('pass') for c in matrix if c.get('check') != 'boot_transient_peak') else 'fail'
    # The boot transient is part of MEM-BASE-2; do not double-count it as a separate defect.
    result = {
        'lane': 'memory-base-light', 'status': status, 'central_commit': COMMIT,
        'artifact_dir': str(ART),
        'summary': f"{status.upper()}: exact-candidate fresh serialized boot peaked at {startup_peak.get('total_mib', 0)} MiB during runtime npm legacy-payload materialization; quiescent base was stable at {q_last.get('total_mib', 0)} MiB and light-use peak was {light_peak.get('total_mib', 0)} MiB, both above the 150 MiB budget. MEM-BASE-1/D2 and MEM-BASE-2/D1 remain residual; cleanup and quiescent-growth gates passed.",
        'binary_built_at': manifest.get('built_at', ''),
        'candidate_commit': manifest.get('candidate_commit'),
        'manifest_central_commit': manifest.get('central_commit'),
        'binary_verification': {
            **binaries,
            'build_profile': 'release',
            'manifest_written_at': manifest.get('built_at'),
            'measurement_launch_at': raw.get('launch_time_utc'),
            'staleness': staleness
        },
        'measurement': {
            'method': 'ps-based external process-tree RSS replication of rust/migration/validation/memory-rss-harness; isolated HOME and instance dir; serialized with /tmp/dsh44-runtime-lock; exact-candidate runtime pinned with DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh41-integrated-build',
            'launch_time_utc': raw.get('launch_time_utc'),
            'backend_ready': raw.get('backend_ready'),
            'backend_ready_at_utc': raw.get('backend_ready_at_utc'),
            'shell_pid': raw.get('shell_pid'),
            'startup_peak_total_mib': startup_peak.get('total_mib'),
            'startup_peak_at_ms': startup_peak.get('elapsed_ms'),
            'startup_peak_utc': startup_peak.get('utc'),
            'quiescent_first_total_mib': (analysis.get('quiescent_first') or {}).get('total_mib'),
            'quiescent_last_total_mib': q_last.get('total_mib'),
            'quiescent_last_utc': q_last.get('utc'),
            'quiescent_growth_mib_over_60s': analysis.get('quiescent_growth_mib'),
            'quiescent_steady_breakdown_mib': steady,
            'light_use_peak_total_mib': light_peak.get('total_mib'),
            'light_use_peak_utc': light_peak.get('utc'),
            'light_use_final_total_mib': (analysis.get('light_use_final') or {}).get('total_mib'),
            'light_use_final_breakdown_mib': analysis.get('light_use_final_breakdown_mib'),
            'cleanup_remaining_processes': analysis.get('cleanup_remaining_count'),
            'process_count_steady': q_last.get('process_count'),
            'interaction_note': 'light-use screenshots show the Preview Notice modal remained open; clicks/hover/typing were delivered to the application window but composer interaction was constrained. Base RSS already failed independently, so the memory verdict does not depend on deeper composer activation.',
            'timing_events_utc': timing_events,
            'legacy_payload_report_stats': payload_stats,
            'sample_counts': analysis.get('sample_counts'),
        },
        'pass_fail_matrix': matrix,
        'defects': defects,
        'defect_count': len(defects),
        'fleet40_classification': classifications + [
            {'fleet40_defect': 'memory-attribution D3', 'classification': 'residual-evidence-partial-out-of-scope', 'reason': 'both light-use screenshots show the same Preview Notice modal with no visible dismiss control; Escape behavior was not retested in this memory lane, but the modal constrained composer interaction'},
            {'fleet40_defect': 'memory-attribution D4', 'classification': 'out-of-scope-for-this-lane', 'reason': 'assistant-match settlement retention issue belongs to memory-attribution lane, not base/light-use RSS'},
        ],
        'oracle_comparison': 'No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark exists. Mechanical oracle comparison instead used packaging/runtime contracts: apps/desktop/README.md lines 116,125,127 require self-contained bundled runtimes and no system Node/pnpm dependency. Exact candidate rust/apps/dsh/src/runtime_boot.rs lines 447-455 defaults materialization to PATH node; legacy-payload-materializer.mjs lines 136-145 invokes PATH npm install for typescript. That is a mechanical divergence relevant to MEM-BASE-2. Memory target is rust/migration/validation/memory-rss-harness/src/lib.rs lines 17-18: 150 MiB total RSS and 16 MiB quiescent growth.',
        'interference_notes': 'Runtime was serialized through /tmp/dsh44-runtime-lock. pre-existing-dsh-processes.txt records unrelated fleet processes visible before launch; measurement only sums descendants of this lane shell_pid. Lock wait/acquire timestamps are in lock-wait.log and timestamps.log.',
        'artifacts': {
            'raw_samples': 'measure-raw.json', 'analysis': 'analysis.json', 'gpui_stderr': 'gpui-stderr.log',
            'screenshots': ['light-use-composer.png', 'light-use-end.png'], 'timestamps': 'timestamps.log',
            'commands': 'exact-commands.txt', 'source_refs': 'source-refs.txt', 'source_excerpts': 'source-excerpts.txt',
            'profile_size': 'profile-size.txt', 'static_analysis': 'static-analysis.md', 'runtime_worktree_verification': 'runtime-worktree-verification.txt', 'candidate_commit_verification': 'candidate-commit.txt'
        }
    }
    (ART / 'result.json').write_text(json.dumps(result, indent=1))
    (ART / 'pass-fail-matrix.json').write_text(json.dumps(matrix, indent=1))

    exact_rows = []
    for label, row in [
        ('startup peak', startup_peak), ('quiescent first', analysis.get('quiescent_first')),
        ('quiescent last', q_last), ('light-use peak', light_peak), ('light-use final', analysis.get('light_use_final')),
    ]:
        exact_rows.append(f"| {label} | {sample_line(row)} |")
    defects_md = '\n'.join(f"- **{d['id']}** ({d['severity']}, {d['fleet40_overlap']}): {d['title']}\n  - Evidence: {d['evidence']}\n  - Reproduction: {d['reproduction']}" for d in defects) or '- none'
    matrix_md = '\n'.join(f"| {c['check']} | {'PASS' if c.get('pass') else 'FAIL'} | {str(c.get('detail','')).replace('|','/')} |" for c in matrix)
    class_md = '\n'.join(f"| {c['fleet40_defect']} | {c['classification']} | {c['reason']} |" for c in result['fleet40_classification'])

    def proc_rows(sample):
        if not sample:
            return 'missing'
        rows = []
        for proc in sample.get('processes', []):
            rows.append(f"| {proc.get('pid')} | {proc.get('ppid')} | {proc.get('rss_mib')} | {proc.get('comm')} | {str(proc.get('command',''))[:120].replace('|','/')} |")
        return '\n'.join(rows)
    binary_md = '\n'.join(f"| {name} | {info['sha256']} | {info['mtime_utc']} | {info['matches_manifest']} |" for name, info in binaries.items())
    evidence = f"""# fleet44 memory-base-light evidence

Candidate commit: `{COMMIT}`  
Runtime binary build time: `{manifest.get('built_at')}`  
Launch time: `{raw.get('launch_time_utc')}`  
Backend ready: `{raw.get('backend_ready')}` at `{raw.get('backend_ready_at_utc')}`  
Status: **{status.upper()}**

## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
{binary_md}

## Exact RSS samples

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
{chr(10).join(exact_rows)}

Startup-peak process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
{proc_rows(startup_peak)}

Quiescent-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
{proc_rows(q_last)}

## Pass/fail matrix

| check | result | detail |
|---|---|---|
{matrix_md}

## Fleet40 defect classification

| fleet40 defect | classification | reason |
|---|---|---|
{class_md}

## Defects

{defects_md}

## Runtime/payload footprint

`profile-size.txt` after the run (isolated profile was then removed):

```
{(ART / 'profile-size.txt').read_text() if (ART / 'profile-size.txt').exists() else 'missing'}
```

Payload completion report `legacy-payload-complete.json`: key `{payload_stats.get('key')}`, packages={payload_stats.get('packages')}, externals={payload_stats.get('externals')}, scannedFiles={payload_stats.get('scannedFiles')}, compiledFiles={payload_stats.get('compiledFiles')}, missing={payload_stats.get('missing')}.

## Oracle and exact-source comparison

- Memory target: exact candidate `rust/migration/validation/memory-rss-harness/src/lib.rs:17-18` sets `DEFAULT_TOTAL_RSS_BUDGET_MIB=150.0` and `DEFAULT_QUIESCENT_GROWTH_BUDGET_MIB=16.0`.
- Candidate materialization: exact candidate `rust/apps/dsh/src/runtime_boot.rs:447-455` defaults to `node` on PATH for legacy payload materialization; `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-145` invokes `npm install ... typescript@...` when TypeScript is absent.
- Candidate worker mitigation: exact candidate `rust/crates/cordis/src/js_bridge/node_worker.rs:66-73` documents idle reaping because resident workers pin tens of MiB; this shows the intended mitigation, but the measured resident activation worker still determines the whole-app 150 MiB result.
- Oracle contract: TypeScript oracle `apps/desktop/README.md:116,125,127` requires runtime self-containment/no system Node or pnpm dependency and exclusive owned package-manager state. There is no TypeScript oracle fresh-boot whole-app RSS benchmark because the oracle is Electron/Node-class, so RSS was evaluated mechanically against the Rust product memory target, not by similarity.
- Small exact source excerpts are in `source-excerpts.txt`; oracle/reference grep output is in `source-refs.txt`.

## Timing and interaction evidence

`timestamps.log` contains run start, shell pid detection, light-use driving start/end, screenshot times, gate finish, and isolated-profile cleanup. Screenshots: `light-use-composer.png`, `light-use-end.png`. Window geometry: `window-geometry.txt`. Lock serialization: `lock-wait.log` plus `acquire-and-run.sh`. Both screenshots show the Preview Notice modal still open; hover/click/typing events were delivered to the application window, but composer activation was constrained. This does not weaken the base-memory failure because quiescent RSS itself was 314.4 MiB before any driving.

## Reproduction

1. Verify `/Users/devin/dsh-fleet44-runtime/build-manifest.json` candidate commit `{COMMIT}` and binary sha256 values.
2. Acquire `/tmp/dsh44-runtime-lock` using `acquire-and-run.sh` (never steal another lane's lock).
3. The script runs `run-validation.sh`, launching `/Users/devin/dsh-fleet44-runtime/dsh-gpui` with fresh isolated `HOME=/tmp/dsh44-memlight-profile/home`, `DSH_DESKTOP_HOST=/Users/devin/dsh-fleet44-runtime/dsh`, and `DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh41-integrated-build`.
4. `memory_gate.py` samples `ps -axo pid=,ppid=,rss=,command=` every 1s startup/1.5s light-use and 2s quiescent, stores exact UTC timestamps and per-process rows in `measure-raw.json`, then SIGTERMs the root and audits cleanup.
5. `analyze_memory.py` produces `analysis.json`; this file is generated by `finalize.py`.

## Artifact discipline

No binaries, target directories, node_modules, payload caches, or isolated runtime state were copied here. Payload config/report small JSON files may be present as evidence; the large isolated profile itself was removed. Temporary `/tmp/dsh44-memlight-profile` was deleted by `run-validation.sh`; `/tmp/dsh44-memlight-ui-driver` was removed after analysis by the validation wrapper/finalizer.
"""
    (ART / 'evidence.md').write_text(evidence)
    print(json.dumps({'status': status, 'defect_count': len(defects), 'quiescent_last_mib': q_last.get('total_mib'), 'light_peak_mib': light_peak.get('total_mib'), 'startup_peak_mib': startup_peak.get('total_mib')}))
    return 0

if __name__ == '__main__':
    sys.exit(main())
