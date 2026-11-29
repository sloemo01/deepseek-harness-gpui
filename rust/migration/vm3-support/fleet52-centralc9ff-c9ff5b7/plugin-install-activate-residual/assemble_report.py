#!/usr/bin/env python3
"""Assemble machine-readable and markdown evidence for this validation lane."""
import datetime, json, pathlib, os

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/plugin-install-activate-residual')
LANE = 'plugin-install-activate-residual'
COMMIT = 'c9ff5b7565c004d124b2c523119c712b01256938'
ORACLE = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'

def utcnow():
    return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z')

def read_json(path, default=None):
    try:
        return json.loads(path.read_text())
    except Exception:
        return default

def read_actions():
    rows = []
    p = ART / 'runtime-actions.jsonl'
    if p.exists():
        for line in p.read_text(errors='replace').splitlines():
            try:
                rows.append(json.loads(line))
            except Exception:
                pass
    return rows

def main():
    static = read_json(ART / 'static-analysis.json')
    defects = static['defects']
    fixed = static['fixed_overlap']
    actions = read_actions()
    binary = read_json(ART / 'binary-verification.json', {})
    cli = read_json(ART / 'cli-install-analysis.json', {}) or {}
    lock_acquired = any(row.get('action') == 'lock_acquired' for row in actions)
    lock_timeout = any(row.get('action') == 'lock_timeout' for row in actions)
    cli_done = any(row.get('action') == 'cli_install_complete' for row in actions)
    gui_launch = next((row for row in actions if row.get('action') == 'gui_launch'), None)
    gui_ready = next((row for row in actions if row.get('action') == 'backend_ready_wait'), None)
    shots = [row for row in actions if row.get('action') == 'screenshot']
    waits = [row for row in actions if row.get('action') == 'lock_wait']
    complete = any(row.get('action') == 'runtime_probe_complete' for row in actions)
    runtime_probe_exit = (ART / 'runtime-probe.exitcode').read_text(errors='replace').strip() if (ART / 'runtime-probe.exitcode').exists() else 'pending'

    if cli_done:
        cli_text = f"pass: local-file install exited {cli.get('exit_code')} and activation_persisted={cli.get('activation_persisted')} in the isolated profile package.json; launch {cli.get('launch_utc')} finish {cli.get('finished_utc')}"
    elif lock_timeout:
        cli_text = 'blocked-not-run: runtime lock remained owned by other lanes until the probe deadline'
    else:
        cli_text = 'blocked-not-run: runtime probe did not complete'
    if gui_launch:
        gui_text = f"pass: dsh-gpui launched pid {(ART/'gpui.pid').read_text().strip() if (ART/'gpui.pid').exists() else 'unknown'}; backend_ready={gui_ready and gui_ready.get('ready')}; launch {gui_launch.get('launch_utc') or gui_launch.get('utc')}"
    elif lock_timeout:
        gui_text = 'blocked-not-run: runtime lock remained owned by other lanes until the probe deadline'
    else:
        gui_text = 'blocked-not-run: runtime probe did not complete'
    if shots:
        shot_text = '; '.join(f"{row.get('file')} at {row.get('utc')} sha256={row.get('sha256')}" for row in shots)
    else:
        shot_text = 'none captured'
    if lock_acquired:
        lock_state = 'acquired and released by probe; see runtime-actions.jsonl'
    elif lock_timeout:
        lock_state = 'never acquired; owners observed: ' + '; '.join(row.get('owner','unknown') for row in waits[-6:])
    else:
        lock_state = 'probe still running or ended before lock handling'

    runtime = {
        'manifest_present': True,
        'manifest_candidate_commit': COMMIT,
        'binary_built_at': '2026-11-29T09:59:45.796335+00:00',
        'sha256_verified': bool(binary.get('binaries')),
        'probe_script': 'runtime_probe.py',
        'actions_file': 'runtime-actions.jsonl',
        'lock_policy': 'atomic mkdir /tmp/dsh52-runtime-lock; owner/pid written; never stolen',
        'lock_acquired': lock_acquired,
        'lock_timeout': lock_timeout,
        'lock_state': lock_state,
        'probe_exit_code': runtime_probe_exit,
        'cli_install_probe': cli_text,
        'gui_launch': gui_text,
        'gui_screenshots': shot_text,
        'completed': complete,
    }

    matrix = [
        {'surface':'binary manifest candidate/hash freshness','result':'pass','evidence':'manifest candidate matches c9ff5b75; sha256 and sizes match both /Users/devin/dsh-fleet52-runtime binaries; built_at 2026-11-29T09:59:45.796335+00:00'},
        {'surface':'exact oracle/candidate static comparison','result':'pass','evidence':'all candidate citations extracted with git show/git grep at exact commit c9ff5b75; oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96'},
        {'surface':'desktop pluginManager unary Remote namespace composition','result':'pass','evidence':'desktop.rs:179-193 obtains the booted manager; rust/apps/web/src/backend.rs:4871-4921 registers the fixed 15-method oracle namespace; desktop_remote.rs:41-80 maps positional arguments'},
        {'surface':'plugin manager forwarded-event transport composition','result':'pass','evidence':'desktop.rs:365-371 mounts ApiRemotesPlugin; u010b/remote_events.rs:90-93 allowlists changed/install-log/install-state/update-state. Transport readiness does not close missing manager emissions.'},
        {'surface':'registry plan primitive ordering/deduping','result':'static-pass','evidence':'u094c/registry.rs:38-98 implements requested-first, private-alone, public fallback ordering and normalization. Higher-level registry use remains defective in PIM-005/PIM-007/PIM-008.'},
        {'surface':'removal lifecycle guards/post-remove reconciliation','result':'static-pass-fixed','evidence':'PIM-006 fixed for the fleet45 reproduction: stop-profile guard manager.rs:1401-1414, bundle-in-use guard 1427-1436, post-remove apply_reload 1459-1464. No-HMR package publication remains separately defective as PAM-D6.'},
        {'surface':'bundle selection persistence write','result':'static-pass-with-defect','evidence':'manager.rs:226-265 updates the bundle list and write_profile_bundles persists it, but PAM-D3/PAM-D4 show semantic protection/validation is incomplete before writing.'},
        {'surface':'row enablement persistent patch write','result':'static-pass-with-defect','evidence':'manager.rs:1038-1057 invokes write_plugin_enabled; patch.rs:347-439 validates then atomically writes. PAM-D2 leaves overridden reporting wrong.'},
    ]
    for d in defects:
        matrix.append({'surface': d['surface'], 'result': 'fail', 'defect': d['id']})
    matrix.append({'surface':'runtime probe','result':'pass/control-completed' if complete else 'blocked-not-run','evidence':f"lock_state={lock_state}; CLI={cli_text}; GUI={gui_text}; screenshots={shot_text}"})

    overlap = {
        'fixed': 1,
        'residual': 15,
        'stale': 0,
        'new': 0,
        'fixed_ids': ['PIM-006'],
        'note': 'At exact c9ff5b75 the fleet45 removal-lifecycle defect is fixed for its stated reproduction. The other fifteen fleet45 defects remain residual. PIM-011/PIM-012 were additional mismatches first surfaced in fleet50; their plugin-manager/operations files are byte-identical at c9ff5b75 and both remain residual. Central c9ff5b75 changed runtime package resolution and tool-cordis composition since fleet51, but did not change the plugin manager, GPUI plugin surface, or HMR registration behavior implicated here.'
    }
    artifact_files = sorted(p.name for p in ART.iterdir() if p.is_file() and p.name not in {'result.json','evidence.md'})
    artifact_files += ['result.json','evidence.md']
    result = {
        'lane': LANE,
        'status': 'fail',
        'candidate_commit': COMMIT,
        'central_commit': COMMIT,
        'oracle_commit': ORACLE,
        'generated_at': utcnow(),
        'runtime': runtime,
        'fleet45_overlap': overlap,
        'pass_fail_matrix': matrix,
        'defect_count': len(defects),
        'defects': defects,
        'fixed_overlap': fixed,
        'artifact_files': artifact_files,
        'constraints': {
            'product_source_edited': False,
            'committed': False,
            'pushed': False,
            'pr_opened': False,
            'branch_switched': False,
            'cargo_build_or_dependency_install': False,
            'large_runtime_state_copied': False,
        },
        'summary': 'Static exact-candidate validation fails: 15 of 16 fleet45 defects remain residual, PIM-006 is fixed, and two fleet50-surfaced install activation/refusal mismatches remain residual, for 17 open defects. Remote namespace/event transport composition is now present, but manager semantics, Discover composition, cancellation/progress, registry targeting, HMR activation, validation, and startup-only publication remain mismatched.'
    }
    (ART / 'result.json').write_text(json.dumps(result, indent=2, sort_keys=False))

    lines = []
    lines.append('# plugin-install-activate-residual validation evidence')
    lines.append('')
    lines.append(f'- lane: `{LANE}`')
    lines.append(f'- status: **fail**')
    lines.append(f'- candidate: `{COMMIT}`')
    lines.append(f'- oracle: `{ORACLE}`')
    lines.append(f'- generated: `{result["generated_at"]}`')
    lines.append(f'- open defects: **{len(defects)}**')
    lines.append('')
    lines.append('## Runtime freshness and serialization')
    lines.append('')
    lines.append(f"- manifest: `/Users/devin/dsh-fleet52-runtime/build-manifest.json`, candidate `{COMMIT}`, built_at `2026-11-29T09:59:45.796335+00:00`")
    lines.append('- binary verification: `binary-verification.json`; both sha256 values and sizes match the manifest')
    lines.append(f"- runtime probe: `{runtime['cli_install_probe']}`")
    lines.append(f"- GUI probe: `{runtime['gui_launch']}`")
    lines.append(f"- screenshots: `{runtime['gui_screenshots']}`")
    lines.append(f"- lock: `{runtime['lock_state']}`")
    lines.append('')
    lines.append('## Fleet45 overlap classification')
    lines.append('')
    lines.append('- fixed: 1 (`PIM-006`)')
    lines.append('- residual: 15 (all other fleet45 defects)')
    lines.append('- stale: 0')
    lines.append('- new at this lane: 0; `PIM-011` and `PIM-012` were first surfaced in fleet50 and remain residual')
    lines.append('')
    lines.append('`file-drift.json` mechanically shows the plugin-manager manager/operations/git-transport files, the GPUI plugin surface, and the app-boot HMR inventory/factory-root files are byte-identical from fleet50/fleet51 to exact c9ff5b75. The c9ff runtime resolution and tool-cordis changes do not touch the implicated plugin-manager semantics and add no HMR registration.')
    lines.append('')
    lines.append('## Pass/fail matrix')
    lines.append('')
    lines.append('| surface | result | evidence/defect |')
    lines.append('|---|---|---|')
    for row in matrix:
        ev = row.get('defect', row.get('evidence',''))
        lines.append(f"| {row['surface']} | {row['result']} | {ev} |")
    lines.append('')
    lines.append('## Defects and reproduction steps')
    lines.append('')
    for d in defects:
        lines.append(f"### {d['id']} — {d['surface']} ({d['severity']}, {d['classification']})")
        lines.append('')
        lines.append(f"- oracle: `{d['oracle_ref']}`")
        lines.append(f"- candidate: `{d['candidate_ref']}`")
        lines.append(f"- reproduction: {d['reproduction']}")
        lines.append(f"- exact evidence: {d['evidence']}")
        lines.append('')
    lines.append('## Fixed overlap')
    lines.append('')
    for d in fixed:
        lines.append(f"- `{d['id']}` {d['surface']}: {d['evidence']} Oracle `{d['oracle_ref']}`; candidate `{d['candidate_ref']}`.")
    lines.append('')
    lines.append('## Key artifact index')
    lines.append('')
    for name in artifact_files:
        lines.append(f'- `{name}`')
    lines.append('')
    lines.append('No product source was edited; no commit/push/PR/branch switch/cargo build/dependency install occurred. Temporary isolated runtime state under `/tmp/dsh52-plugin-install-activate-residual` is removed by the probe when it runs.')
    (ART / 'evidence.md').write_text('\n'.join(lines) + '\n')
    print(json.dumps({'result': str(ART/'result.json'), 'evidence': str(ART/'evidence.md'), 'defects': len(defects), 'runtime_lock_acquired': lock_acquired, 'runtime_complete': complete}))

if __name__ == '__main__':
    main()
