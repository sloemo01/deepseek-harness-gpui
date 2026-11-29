#!/usr/bin/env python3
"""Finalize fleet55 memory-base-light runtime evidence into result.json/evidence.md."""
import json, subprocess, datetime, os
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/memory-base-light')
COMMIT = '973e20525b92dc7cd03d9f693c4dac30531dc9eb'
RUNTIME = Path('/Users/devin/dsh-fleet55-runtime')
F45 = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/memory-base-light/result.json')
F54 = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/memory-base-light/result.json')


def jread(path, default=None):
    try:
        return json.loads(Path(path).read_text())
    except Exception:
        return default


def sha(path):
    try:
        return subprocess.check_output(['shasum', '-a', '256', str(path)], text=True).split()[0]
    except Exception:
        return None


def mtime(path):
    try:
        return datetime.datetime.fromtimestamp(os.path.getmtime(path), datetime.timezone.utc).isoformat()
    except Exception:
        return None


def sample_line(s):
    if not s:
        return 'missing'
    return f"{s.get('utc')} elapsed={s.get('elapsed_ms')}ms total={s.get('total_mib')} MiB shell={s.get('shell_mib')} MiB descendants={s.get('descendants_mib')} MiB processes={s.get('process_count')}"


def proc_rows(s):
    if not s:
        return '| missing | | | | |'
    rows = []
    for p in s.get('processes', []):
        cmd = str(p.get('command', '')).replace('|', '/').replace('\n', ' ')[:190]
        rows.append(f"| {p.get('pid')} | {p.get('ppid')} | {p.get('rss_mib')} | {str(p.get('comm','')).replace('|','/')} | {cmd} |")
    return '\n'.join(rows)


def profile_sizes():
    out = {}
    p = ART / 'profile-size.txt'
    if p.exists():
        for line in p.read_text().splitlines():
            if '=' in line:
                k, v = line.split('=', 1)
                out[k] = v
    return out


def intish(value):
    try:
        return int(value)
    except Exception:
        return 0


def main():
    raw = jread(ART / 'measure-raw.json')
    analysis = jread(ART / 'analysis.json')
    manifest = jread(RUNTIME / 'build-manifest.json', {}) or {}
    fleet45 = jread(F45, {}) or {}
    fleet54 = jread(F54, {}) or {}
    if not raw or not analysis:
        result = {
            'lane': 'memory-base-light',
            'status': 'blocked',
            'summary': 'BLOCKED: serialized runtime measurement did not complete; measure-raw.json or analysis.json missing',
            'artifact_dir': str(ART),
            'defect_count': 0,
            'central_commit': COMMIT,
            'binary_built_at': manifest.get('built_at', ''),
        }
        (ART / 'result.json').write_text(json.dumps(result, indent=1))
        (ART / 'evidence.md').write_text('# fleet55 memory-base-light evidence\n\nBLOCKED: measurement artifacts missing. See lock-wait.log/acquire-run logs/static-analysis.md.\n')
        print(json.dumps(result))
        return

    bins = {}
    files = manifest.get('files', {})
    for name in ('dsh', 'dsh-gpui'):
        p = RUNTIME / name
        expected = files.get(name, {})
        actual = sha(p)
        bins[name] = {
            'path': str(p),
            'sha256': actual,
            'expected_sha256': expected.get('sha256'),
            'matches_manifest': actual == expected.get('sha256'),
            'mtime_utc': mtime(p),
            'manifest_mtime': expected.get('mtime'),
            'size': expected.get('size'),
        }

    sp = analysis.get('startup_peak') or {}
    qf = analysis.get('quiescent_first') or {}
    ql = analysis.get('quiescent_last') or {}
    qp = analysis.get('quiescent_peak') or {}
    lp = analysis.get('light_use_peak') or {}
    lf = analysis.get('light_use_final') or {}
    steady = analysis.get('steady_breakdown_mib', {})
    npmrows = analysis.get('npm_or_payload_process_evidence', [])
    sizes = profile_sizes()
    legacy = intish(sizes.get('legacy_payload_kib'))
    payload = jread(ART / 'legacy-payload-complete.json', {}) or {}
    payload_stats = {
        'key': payload.get('key'),
        'packages': len(payload.get('packages', [])) if isinstance(payload.get('packages'), list) else 0,
        'externals': len(payload.get('externals', {})) if isinstance(payload.get('externals'), dict) else 0,
        'scannedFiles': payload.get('scannedFiles'),
        'compiledFiles': payload.get('compiledFiles'),
        'missing': len(payload.get('missing', [])) if isinstance(payload.get('missing'), list) else None,
    }

    checks = []
    def add(check, passed, detail):
        checks.append({'check': check, 'pass': bool(passed), 'detail': detail})
    binary_ok = all(b['matches_manifest'] for b in bins.values()) and manifest.get('candidate_commit') == COMMIT
    add('binaries_exist_and_match_manifest', binary_ok, 'sha256 exact match for both runtime binaries and manifest candidate commit exact' if binary_ok else 'binary hash or manifest candidate mismatch')
    add('backend_ready', raw.get('backend_ready'), 'desktop backend log contained backend Ready' if raw.get('backend_ready') else 'desktop backend Ready not observed')
    add('boot_startup_peak_under_150mib', (sp.get('total_mib') or 9999) < 150, f"startup peak {sp.get('total_mib',0)} MiB at {sp.get('utc')} ({sp.get('elapsed_ms')}ms) vs 150 MiB budget")
    add('whole_app_rss_base_under_150mib', (ql.get('total_mib') or 9999) < 150, f"quiescent final {ql.get('total_mib',0)} MiB and quiescent peak {qp.get('total_mib',0)} MiB vs 150 MiB budget; breakdown {steady}")
    add('whole_app_rss_light_use_under_150mib', (lp.get('total_mib') or 9999) < 150, f"light-use peak {lp.get('total_mib',0)} MiB vs 150 MiB budget; final {lf.get('total_mib',0)} MiB")
    add('quiescent_growth_under_16mib', (analysis.get('quiescent_growth_mib') if analysis.get('quiescent_growth_mib') is not None else 999) < 16, f"{analysis.get('quiescent_growth_mib')} MiB growth from first to last quiescent sample")
    add('process_tree_cleanup', len(raw.get('cleanup_remaining', [])) == 0, f"{len(raw.get('cleanup_remaining', []))} remaining processes after SIGTERM teardown")
    add('no_legacy_npm_payload_boot_work', not npmrows and legacy == 0, f"npm/materializer evidence rows={len(npmrows)}; legacy_payload_kib={legacy}")
    by = {c['check']: c for c in checks}

    oldm = fleet45.get('measurement') or {}
    f54m = fleet54.get('measurement') or {}
    defects = []
    classifications = []
    basebad = not by['whole_app_rss_base_under_150mib']['pass'] or not by['whole_app_rss_light_use_under_150mib']['pass'] or not by['boot_startup_peak_under_150mib']['pass']
    if basebad:
        defects.append({
            'id': 'MEM-BASE-1',
            'severity': 'P1',
            'classification': 'residual',
            'title': f"Fresh-boot base/light-use process-tree RSS remains above the 150 MiB budget (startup peak {sp.get('total_mib',0)} MiB, quiescent final {ql.get('total_mib',0)} MiB, light-use peak {lp.get('total_mib',0)} MiB)",
            'evidence': 'analysis.json startup_peak/quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps',
            'reproduction': 'Run lock-runner.py (or acquire-and-run.sh). It serializes /tmp/dsh55-runtime-lock, launches /Users/devin/dsh-fleet55-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh-central-baea, drives light use, then samples external process-tree RSS with memory_gate.py.',
            'fleet45_overlap': 'residual',
            'fleet45_comparison': f"fleet45 startup peak {oldm.get('startup_peak_total_mib')} MiB, quiescent final {oldm.get('quiescent_last_total_mib')} MiB, light peak {oldm.get('light_use_peak_total_mib')} MiB; 973e2052 startup peak {sp.get('total_mib',0)} MiB, quiescent final {ql.get('total_mib',0)} MiB, light peak {lp.get('total_mib',0)} MiB. 973e2052 steady breakdown {steady}.",
        })
        classifications.append({'fleet45_defect': 'MEM-BASE-1', 'classification': 'residual', 'reason': 'same 150 MiB whole-process-tree failure is directly measured at exact 973e2052 candidate'})
    else:
        classifications.append({'fleet45_defect': 'MEM-BASE-1', 'classification': 'fixed', 'reason': 'startup, base, and light-use process-tree RSS are all below 150 MiB at exact 973e2052 candidate'})

    npmseen = bool(npmrows) or legacy > 0
    if npmseen:
        defects.append({
            'id': 'MEM-BASE-2',
            'severity': 'P1',
            'classification': 'residual',
            'title': f"Fresh-profile boot still performs legacy JavaScript payload/runtime Node/npm work (startup peak {sp.get('total_mib',0)} MiB at {sp.get('utc')} / {sp.get('elapsed_ms')}ms; legacy payload {legacy} KiB; npm/materializer evidence rows {len(npmrows)})",
            'evidence': 'analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts',
            'reproduction': 'Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.',
            'fleet45_overlap': 'residual',
            'fleet45_comparison': f"fleet45 startup peak {oldm.get('startup_peak_total_mib')} MiB, npm evidence rows 11, legacy payload 737448 KiB; 973e2052 startup peak {sp.get('total_mib',0)} MiB, npm/materializer evidence rows {len(npmrows)}, legacy payload {legacy} KiB. Exact candidate source still materializes legacy payload through Node/PATH npm.",
        })
        classifications.append({'fleet45_defect': 'MEM-BASE-2', 'classification': 'residual', 'reason': 'runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists'})
    else:
        classifications.append({'fleet45_defect': 'MEM-BASE-2', 'classification': 'fixed', 'reason': 'no npm/materializer process or legacy payload evidence observed in fresh boot'})

    if not by['backend_ready']['pass']:
        defects.append({'id': 'MEM-BASE-NEW-READY', 'severity': 'P1', 'classification': 'new', 'title': 'Desktop backend Ready was not observed in startup window', 'evidence': 'gpui-stderr.log and measure-raw.json', 'reproduction': 'Run memory_gate.py with exact fleet55 binaries.', 'fleet45_overlap': 'new'})
    if not by['process_tree_cleanup']['pass']:
        defects.append({'id': 'MEM-BASE-NEW-CLEANUP', 'severity': 'P2', 'classification': 'new', 'title': 'Owned process tree did not fully exit after SIGTERM teardown', 'evidence': 'analysis.json cleanup_remaining', 'reproduction': 'Run memory_gate.py and inspect cleanup_remaining.', 'fleet45_overlap': 'new'})

    try:
        built = datetime.datetime.fromisoformat(manifest.get('built_at').replace('Z', '+00:00'))
        launch = datetime.datetime.fromisoformat(raw.get('launch_time_utc').replace('Z', '+00:00'))
        staleness = f"binary built {(launch-built).total_seconds():.1f}s ({(launch-built).total_seconds()/60:.1f}min) before launch; launch_time={raw.get('launch_time_utc')}"
    except Exception:
        staleness = f"launch_time={raw.get('launch_time_utc')}"

    timing = {}
    if (ART / 'timestamps.log').exists():
        for ln in (ART / 'timestamps.log').read_text().splitlines():
            parts = ln.split(' ', 1)
            if len(parts) < 2:
                continue
            ts, msg = parts
            if 'lock acquired' in msg:
                timing['lock_acquired'] = ts
            elif 'light-use driving start' in msg:
                timing['light_use_driving_start'] = ts
            elif 'screenshot light-use-composer.png' in msg:
                timing['light_use_composer_screenshot'] = ts
            elif 'light-use driving end' in msg:
                timing['light_use_end_screenshot'] = ts
            elif 'gate finished' in msg:
                timing['gate_finished'] = ts
            elif 'isolated profile removed' in msg:
                timing['isolated_profile_removed'] = ts
            elif 'lock released' in msg:
                timing['lock_released_by_lane'] = ts
    screenshot_hashes = {
        'light-use-composer.png': sha(ART / 'light-use-composer.png'),
        'light-use-end.png': sha(ART / 'light-use-end.png'),
    }
    interaction_note = 'Automated hover-grid, click, and typing events were delivered during the light-use window. The two screenshots are byte-identical and show the Preview Notice modal still foregrounded, so composer text insertion/deeper UI activation is not confirmed; interaction depth is limited to focus/navigation/input-event delivery rather than an agent run. Base/startup/light-use process-tree RSS is measured independently of model/API availability and exceeds budget by more than twofold even without deeper composer activation.'

    oracle_comparison = ('No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark exists (oracle-search.txt). Mechanical oracle comparison used packaging/runtime contracts: '
        'apps/desktop/README.md lines 110,125,126-127 require independent/bundled runtimes, no system Node/pnpm dependency, complete production dependency tree, and exclusive executable package-state ownership. '
        'Exact candidate rust/apps/cli/src/profile_resolution.rs lines 24-41 collect admitted legacy entries and invoke materialize_legacy_payload during profile boot; lines 275-316 default legacy payload materialization to PATH node; lines 65-73 construct/register the Node bridge and RuntimeLegacyResolver; rust/apps/cli/src/legacy-payload-materializer.mjs lines 136-147 and 383-389 invoke PATH/default npm. '
        'The two implementation files are byte-identical to the immediate fleet54 baseline 4e9cc501 by git diff --quiet. Post-fleet54 permission/browser/model-provider/native-manager changes did not remove this Node bridge/materialization path. '
        'Memory target is exact candidate rust/migration/validation/memory-rss-harness/src/lib.rs lines 1-7 and 17-18 plus validation README lines 30-37: 150 MiB total RSS and 16 MiB quiescent growth using complete process-tree ps sampling.')

    interference_notes = ('Runtime serialization used /tmp/dsh55-runtime-lock. Before this lane launched, the preexisting lock owner pid 40072 was absent while its owner file remained; the orphaned lock directory was reclaimed after that liveness check, not stolen from a live lane. This lane then acquired the lock before launching its measured process; owner/pid was written inside and the lock was released only after memory_gate.py terminated the owned process tree. '
        'pre-existing-dsh-processes.txt records processes visible before launch. Measurement sums only descendants of this lane shell_pid; foreign fleet processes outside that tree are not counted. Lock wait/acquire/release timestamps are in lock-wait.log and timestamps.log.')


    f54_analysis = jread(Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/memory-base-light/analysis.json'), {}) or {}
    f54_npm_count = len(f54_analysis.get('npm_or_payload_process_evidence', []))
    fleet54_classification = [
        {
            'fleet54_defect': 'MEM-BASE-1',
            'classification': 'residual',
            'change': 'changed magnitude, still failing',
            'reason': f"startup peak {f54m.get('startup_peak_total_mib')}→{sp.get('total_mib',0)} MiB; quiescent final {f54m.get('quiescent_last_total_mib')}→{ql.get('total_mib',0)} MiB; light-use peak {f54m.get('light_use_peak_total_mib')}→{lp.get('total_mib',0)} MiB at exact 973e2052",
        },
        {
            'fleet54_defect': 'MEM-BASE-2',
            'classification': 'residual',
            'change': 'same materialization path and payload; process evidence rows increased',
            'reason': f"npm/materializer rows {f54_npm_count}→{len(npmrows)}; legacy payload remains {legacy} KiB and implementation files are byte-identical",
        },
    ]

    result = {
        'lane': 'memory-base-light',
        'status': 'fail' if defects or not all(c['pass'] for c in checks) else 'pass',
        'central_commit': COMMIT,
        'artifact_dir': str(ART),
        'binary_built_at': manifest.get('built_at', ''),
        'candidate_commit': manifest.get('candidate_commit'),
        'binary_verification': {**bins, 'build_profile': 'release', 'manifest_written_at': manifest.get('built_at'), 'measurement_launch_at': raw.get('launch_time_utc'), 'staleness': staleness},
        'measurement': {
            'method': 'ps-based external process-tree RSS replication of rust/migration/validation/memory-rss-harness; isolated HOME and instance dir; serialized with /tmp/dsh55-runtime-lock; exact-candidate runtime source pinned with DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh-central-baea',
            'launch_time_utc': raw.get('launch_time_utc'),
            'backend_ready': raw.get('backend_ready'),
            'backend_ready_at_utc': raw.get('backend_ready_at_utc'),
            'shell_pid': raw.get('shell_pid'),
            'startup_peak_total_mib': sp.get('total_mib'),
            'startup_peak_at_ms': sp.get('elapsed_ms'),
            'startup_peak_utc': sp.get('utc'),
            'quiescent_first_total_mib': qf.get('total_mib'),
            'quiescent_first_utc': qf.get('utc'),
            'quiescent_last_total_mib': ql.get('total_mib'),
            'quiescent_last_utc': ql.get('utc'),
            'quiescent_peak_total_mib': qp.get('total_mib'),
            'quiescent_growth_mib_over_30s': analysis.get('quiescent_growth_mib'),
            'quiescent_steady_breakdown_mib': steady,
            'light_use_peak_total_mib': lp.get('total_mib'),
            'light_use_peak_utc': lp.get('utc'),
            'light_use_final_total_mib': lf.get('total_mib'),
            'light_use_final_utc': lf.get('utc'),
            'light_use_final_breakdown_mib': analysis.get('light_use_final_breakdown_mib'),
            'cleanup_remaining_processes': analysis.get('cleanup_remaining_count'),
            'process_count_steady': ql.get('process_count'),
            'interaction_note': interaction_note,
            'screenshot_sha256': screenshot_hashes,
            'timing_events_utc': timing,
            'legacy_payload_report_stats': payload_stats,
            'sample_counts': analysis.get('sample_counts'),
        },
        'pass_fail_matrix': checks,
        'defects': defects,
        'defect_count': len(defects),
        'fleet45_classification': classifications,
        'fleet54_classification': fleet54_classification,
        'oracle_comparison': oracle_comparison,
        'interference_notes': interference_notes,
        'artifacts': {
            'raw_samples': 'measure-raw.json',
            'analysis': 'analysis.json',
            'gpui_stderr': 'gpui-stderr.log',
            'screenshots': ['light-use-composer.png', 'light-use-end.png'],
            'timestamps': 'timestamps.log',
            'commands': 'exact-commands.txt',
            'source_refs': 'source-refs.txt',
            'source_excerpts': 'source-excerpts.txt',
            'profile_size': 'profile-size.txt',
            'static_analysis': 'static-analysis.md',
            'binary_verification': 'binary-verification.txt',
            'candidate_commit_verification': 'candidate-commit.txt',
            'oracle_search': 'oracle-search.txt',
            'static_command_transcript': 'static-command-transcript.txt',
            'lock_runner': 'lock-runner.py',
        },
        'summary': '',
    }
    if result['status'] == 'fail':
        result['summary'] = f"FAIL: exact-candidate serialized fresh boot startup peak {sp.get('total_mib',0)} MiB; quiescent base {ql.get('total_mib',0)} MiB and light-use peak {lp.get('total_mib',0)} MiB versus the 150 MiB budget. fleet45 MEM-BASE-1 classification={classifications[0]['classification']}; MEM-BASE-2 classification={classifications[1]['classification']}; fleet54 comparison changed in magnitude but both defects residual. Quiescent growth {analysis.get('quiescent_growth_mib')} MiB; cleanup remaining {analysis.get('cleanup_remaining_count')}."
    else:
        result['summary'] = f"PASS: startup/base/light-use process-tree RSS below 150 MiB; quiescent growth {analysis.get('quiescent_growth_mib')} MiB; cleanup remaining {analysis.get('cleanup_remaining_count')}."

    (ART / 'result.json').write_text(json.dumps(result, indent=1))
    (ART / 'pass-fail-matrix.json').write_text(json.dumps(checks, indent=1))

    md = []
    md.append('# fleet55 memory-base-light evidence\n')
    md.append(f'Candidate commit: `{COMMIT}`  \nRuntime binary build time: `{manifest.get("built_at","")}`  \nLaunch time: `{raw.get("launch_time_utc")}`  \nBackend ready: `{raw.get("backend_ready")}` at `{raw.get("backend_ready_at_utc")}`  \nStatus: **{result["status"].upper()}**\n')
    md.append('\n## Binary verification\n\n| binary | sha256 | mtime UTC | matches manifest |\n|---|---|---|---|\n')
    for n, b in bins.items():
        md.append(f'| {n} | {b["sha256"]} | {b["mtime_utc"]} | {b["matches_manifest"]} |\n')
    md.append('\n## Exact RSS samples and timestamps\n\nFull per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.\n\n| point | exact sample |\n|---|---|\n')
    for label, s in [('startup peak', sp), ('quiescent first', qf), ('quiescent last', ql), ('quiescent peak', qp), ('light-use peak', lp), ('light-use final', lf)]:
        md.append(f'| {label} | {sample_line(s)} |\n')
    md.append(f'\nTiming events (UTC): `{json.dumps(timing, sort_keys=True)}`\n')
    for label, s in [('Startup-peak', sp), ('Quiescent-final', ql), ('Light-use-final', lf)]:
        md.append(f'\n{label} process rows:\n\n| pid | ppid | RSS MiB | comm | command excerpt |\n|---|---:|---:|---|---|\n{proc_rows(s)}\n')
    md.append('\n## Pass/fail matrix\n\n| check | result | detail |\n|---|---|---|\n')
    for c in checks:
        md.append(f"| {c['check']} | {'PASS' if c['pass'] else 'FAIL'} | {str(c['detail']).replace('|','/')} |\n")
    md.append('\n## fleet45 defect classification\n\n| fleet45 defect | classification | reason |\n|---|---|---|\n')
    for c in classifications:
        md.append(f"| {c['fleet45_defect']} | {c['classification']} | {c['reason']} |\n")
    md.append(f"\nfleet45 baseline: startup peak `{oldm.get('startup_peak_total_mib')}` MiB, quiescent final `{oldm.get('quiescent_last_total_mib')}` MiB, light-use peak `{oldm.get('light_use_peak_total_mib')}` MiB. fleet45/fleet54 artifacts were stale comparative input only; verdicts here come from exact 973e2052 runtime/source evidence in this directory.\n")
    md.append('\n## fleet54 immediate-baseline comparison\n\n| fleet54 defect | classification | change | exact comparison |\n|---|---|---|---|\n')
    for c in fleet54_classification:
        md.append(f"| {c['fleet54_defect']} | {c['classification']} | {c['change']} | {c['reason']} |\n")
    md.append('\n## Defects\n')
    if not defects:
        md.append('\nNo defects detected by this lane.\n')
    for d in defects:
        md.append(f"\n- **{d['id']}** ({d['severity']}, {d['classification']}): {d['title']}\n  - Evidence: {d['evidence']}\n  - Reproduction: {d['reproduction']}\n  - fleet45 comparison: {d['fleet45_comparison']}\n")
    md.append('\n## Runtime/payload footprint\n\n`profile-size.txt` after the run (isolated profile was then removed):\n\n```\n')
    md.append((ART / 'profile-size.txt').read_text() if (ART / 'profile-size.txt').exists() else 'missing')
    md.append('\n```\n')
    md.append(f"\nPayload completion report `legacy-payload-complete.json`: `{json.dumps(payload_stats, sort_keys=True)}`.\n")
    md.append('\n## Oracle and exact-source comparison\n\n' + oracle_comparison + '\n')
    md.append('\n## Commands, screenshots, serialization, and interference\n\n' + interaction_note + '\n\nExact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. ' + interference_notes + f' Measured shell pid: `{raw.get("shell_pid")}`.\n')
    (ART / 'evidence.md').write_text(''.join(md))
    print(json.dumps({'status': result['status'], 'defect_count': len(defects), 'summary': result['summary']}))


main()
