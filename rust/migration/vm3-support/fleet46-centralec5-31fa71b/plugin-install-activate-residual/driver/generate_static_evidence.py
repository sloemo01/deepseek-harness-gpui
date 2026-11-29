#!/usr/bin/env python3
"""Validation-only exact-commit static evidence generator for fleet46 plugin-install-activate-residual."""
import hashlib
import json
import pathlib
import subprocess
from datetime import datetime, timezone

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/plugin-install-activate-residual')
RUST = pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE = pathlib.Path('/Users/devin/repos/deepseek-harness')
COMMIT = '31fa71b4669701467269b310d760e99e69779a77'
FLEET45 = '94dca89161d346718661593dcac0d0b06be36273'
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet46-runtime/build-manifest.json')
COMMAND_LOG = OUT / 'commands.log'


def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')


def record(command, result):
    with COMMAND_LOG.open('a') as f:
        f.write(json.dumps({
            'utc': utc(), 'command': command, 'exit': result.returncode,
            'stdout_bytes': len(result.stdout), 'stderr_bytes': len(result.stderr),
        }, sort_keys=True) + '\n')


def run(args, cwd=None):
    r = subprocess.run(args, cwd=cwd, text=True, capture_output=True, check=False)
    record(' '.join(str(x) for x in args), r)
    return r


def git_show(path):
    r = run(['git', '-C', str(RUST), 'show', f'{COMMIT}:{path}'])
    if r.returncode:
        raise RuntimeError(f'git show {path}: {r.stderr}')
    return r.stdout


def git_grep(pattern, paths):
    args = ['git', '-C', str(RUST), 'grep', '-n', '-E', pattern, COMMIT, '--'] + paths
    r = run(args)
    return {'command': ' '.join(args), 'pattern': pattern, 'paths': paths, 'exit': r.returncode, 'stdout': r.stdout, 'stderr': r.stderr}


def oracle_text(path):
    return (ORACLE / path).read_text()


def oracle_commit():
    return run(['git', '-C', str(ORACLE), 'rev-parse', 'HEAD']).stdout.strip()


def write_excerpt(name, source, ranges, origin):
    lines = source.splitlines()
    chunks = []
    for start, end in ranges:
        chunks.append(f'--- {origin} lines {start}-{end}')
        for n in range(start, min(end, len(lines)) + 1):
            chunks.append(f'{n:5d}\t{lines[n-1]}')
    path = OUT / 'excerpts' / name
    path.write_text('\n'.join(chunks) + '\n')


def write_oracle_excerpt(name, path, ranges):
    write_excerpt(name, oracle_text(path), ranges, f'oracle {path}')


def hash_text(text):
    return hashlib.sha256(text.encode()).hexdigest()


def binary_verification():
    rec = {'verified_at': utc(), 'manifest_path': str(MANIFEST)}
    if not MANIFEST.exists():
        rec.update({'present': False, 'usable': False})
    else:
        manifest = json.loads(MANIFEST.read_text())
        rec.update({'present': True, 'manifest': manifest, 'candidate_commit_match': manifest.get('candidate_commit') == COMMIT, 'binaries': {}})
        for name in ('dsh', 'dsh-gpui'):
            path = MANIFEST.parent / name
            row = {'path': str(path), 'exists': path.exists()}
            if path.exists():
                data = path.read_bytes()
                expected = manifest.get('binaries', {}).get(name, {})
                row.update({
                    'sha256': hashlib.sha256(data).hexdigest(),
                    'expected_sha256': expected.get('sha256'),
                    'sha256_match': hashlib.sha256(data).hexdigest() == expected.get('sha256'),
                    'size': len(data), 'expected_size': expected.get('size'),
                    'size_match': len(data) == expected.get('size'),
                    'mtime_utc': datetime.fromtimestamp(path.stat().st_mtime, timezone.utc).isoformat().replace('+00:00', 'Z'),
                    'manifest_mtime': expected.get('mtime'),
                })
            rec['binaries'][name] = row
        rec['usable'] = bool(rec['candidate_commit_match'] and all(row.get('sha256_match') and row.get('size_match') for row in rec['binaries'].values()))
    (OUT / 'logs' / 'binary-verification.json').write_text(json.dumps(rec, indent=2, sort_keys=True) + '\n')
    return rec


def main():
    for child in ('static', 'excerpts', 'logs'):
        (OUT / child).mkdir(parents=True, exist_ok=True)
    if COMMAND_LOG.exists():
        COMMAND_LOG.unlink()
    generated = utc()
    manager = git_show('rust/crates/boot/plugin-manager/src/units/u094b/manager.rs')
    operations = git_show('rust/crates/boot/plugin-manager/src/units/u094c/operations.rs')
    gpui_pm = git_show('rust/apps/dsh-gpui/src/plugin_manager.rs')
    cargo = git_show('rust/apps/dsh-gpui/Cargo.toml')
    inventory = git_show('rust/crates/boot/app-boot/src/units/u093a/inventory.rs')

    write_excerpt('candidate-manager-install.txt', manager, [(197, 270), (1023, 1287), (1300, 1522), (1523, 1738)], 'candidate rust/crates/boot/plugin-manager/src/units/u094b/manager.rs')
    write_excerpt('candidate-manager-activation.txt', manager, [(244, 270), (652, 866), (868, 1020), (1778, 1790), (2082, 2143)], 'candidate rust/crates/boot/plugin-manager/src/units/u094b/manager.rs')
    write_excerpt('candidate-operations.txt', operations, [(84, 120), (701, 785), (824, 1040)], 'candidate rust/crates/boot/plugin-manager/src/units/u094c/operations.rs')
    write_excerpt('candidate-gpui-plugin-manager.txt', gpui_pm, [(1, 50), (113, 160), (777, 828), (1075, 1088), (1740, 1940), (2168, 2185)], 'candidate rust/apps/dsh-gpui/src/plugin_manager.rs')
    write_excerpt('candidate-composition.txt', cargo, [(35, 90)], 'candidate rust/apps/dsh-gpui/Cargo.toml')
    write_excerpt('candidate-app-boot-inventory.txt', inventory, [(250, 270)], 'candidate rust/crates/boot/app-boot/src/units/u093a/inventory.rs')

    write_oracle_excerpt('oracle-discover.txt', 'packages/client/ui-plugin-market/src/client/index.ts', [(31, 58)])
    write_oracle_excerpt('oracle-plugin-manager-install.txt', 'packages/boot/plugin-manager/src/index.ts', [(663, 724), (746, 807), (853, 946), (990, 1148), (1156, 1187), (1278, 1366)])
    write_oracle_excerpt('oracle-config-ledger.txt', 'packages/client/ui-plugin-manager/src/client/config-ledger.ts', [(52, 98)])
    write_oracle_excerpt('oracle-plugin-page.txt', 'packages/client/ui-plugin-manager/src/client/PluginManagerPage.tsx', [(725, 731), (843, 854)])
    write_oracle_excerpt('oracle-base-patch.txt', 'packages/bundle/base/cordis.patch.yml', [(24, 32)])

    greps = {
        'plugin_market_crate_references': git_grep('dsh-client-ui-plugin-market|dsh_client_ui_plugin_market', ['rust/apps', 'rust/crates']),
        'install_log_event_references': git_grep('PLUGIN_MANAGER_INSTALL_LOG_EVENT', ['rust/crates/boot/plugin-manager/src']),
        'update_state_event_references': git_grep('PLUGIN_MANAGER_UPDATE_STATE_EVENT', ['rust/crates/boot/plugin-manager/src']),
        'git_transport_manager_references': git_grep('git_transport|GitTransport|preflight', ['rust/crates/boot/plugin-manager/src/units/u094b/manager.rs']),
        'hmr_production_composition': git_grep('HmrPlugin|@deepseek-ai/dsh-hmr|dsh_boot_hmr', ['rust/apps', 'rust/crates/boot/app-boot', 'rust/crates/bundle']),
        'overridden_application': git_grep('ChangeApplication::Overridden', ['rust/crates/boot/plugin-manager/src/units/u094b/manager.rs']),
        'management_required_bundle_guard': git_grep('ManagementRequired', ['rust/crates/boot/plugin-manager/src/units/u094b/manager.rs']),
        'config_ledger_dynamic_assignments': git_grep('ledger\\.(bundles|rows|sections)', ['rust/apps/dsh-gpui/src/plugin_manager.rs']),
        'package_resolution_refresh': git_grep('refresh_packages|pluginPackages|package resolution', ['rust/crates/boot/plugin-manager/src/units/u094b/manager.rs']),
    }
    mech = []
    mech.append(f'generated_at={generated}')
    mech.append(f'candidate={COMMIT}')
    for name, row in greps.items():
        mech.append(f'\n## {name}\ncommand: {row["command"]}\nexit: {row["exit"]}\n{row["stdout"]}{row["stderr"]}')
    (OUT / 'static' / 'mechanical-grep.txt').write_text('\n'.join(mech) + '\n')

    # Change control since fleet45 for every file directly implicated by the defects.
    relevant_paths = [
        'rust/crates/boot/plugin-manager', 'rust/apps/dsh-gpui/src/plugin_manager.rs',
        'rust/crates/client/ui-plugin-market', 'rust/crates/client/ui-plugin-manager',
        'rust/crates/boot/app-boot/src/units/u093a/inventory.rs', 'rust/apps/dsh-gpui/Cargo.toml',
    ]
    diff = run(['git', '-C', str(RUST), 'diff', '--name-status', f'{FLEET45}..{COMMIT}', '--'] + relevant_paths)
    (OUT / 'static' / 'fleet45-to-candidate-relevant-diff.txt').write_text(diff.stdout + diff.stderr)
    full_rust_diff = run(['git', '-C', str(RUST), 'diff', '--name-only', f'{FLEET45}..{COMMIT}', '--', 'rust'])
    (OUT / 'static' / 'fleet45-to-candidate-all-rust-diff.txt').write_text(full_rust_diff.stdout + full_rust_diff.stderr)

    fingerprints = {}
    for name, text in {'manager': manager, 'operations': operations, 'gpui_plugin_manager': gpui_pm, 'cargo': cargo, 'inventory': inventory}.items():
        old = run(['git', '-C', str(RUST), 'show', f'{FLEET45}:{"rust/crates/boot/plugin-manager/src/units/u094b/manager.rs" if name=="manager" else "rust/crates/boot/plugin-manager/src/units/u094c/operations.rs" if name=="operations" else "rust/apps/dsh-gpui/src/plugin_manager.rs" if name=="gpui_plugin_manager" else "rust/apps/dsh-gpui/Cargo.toml" if name=="cargo" else "rust/crates/boot/app-boot/src/units/u093a/inventory.rs"}'])
        fingerprints[name] = {'candidate_sha256': hash_text(text), 'fleet45_sha256': hash_text(old.stdout) if old.returncode == 0 else None, 'unchanged_since_fleet45': old.returncode == 0 and old.stdout == text}
    (OUT / 'static' / 'file-fingerprints.json').write_text(json.dumps(fingerprints, indent=2, sort_keys=True) + '\n')

    only_market_own_manifest = greps['plugin_market_crate_references']['stdout'].strip().splitlines() == [f'{COMMIT}:rust/crates/client/ui-plugin-market/Cargo.toml:2:name = "dsh-client-ui-plugin-market"']
    no_market_dep = 'dsh-client-ui-plugin-market' not in cargo
    install_log_lines = [line for line in greps['install_log_event_references']['stdout'].splitlines() if line.strip()]
    update_lines = [line for line in greps['update_state_event_references']['stdout'].splitlines() if line.strip()]
    analysis = {
        'generated_at': generated,
        'candidate_commit': COMMIT,
        'fleet45_commit': FLEET45,
        'oracle_commit': oracle_commit(),
        'binary': binary_verification(),
        'file_fingerprints': fingerprints,
        'facts': {
            'plugin_market_references_only_own_manifest': only_market_own_manifest,
            'gpui_cargo_lacks_plugin_market_dependency': no_market_dep,
            'install_log_event_reference_count': len(install_log_lines),
            'install_log_event_only_declaration': len(install_log_lines) == 1 and '1783' in install_log_lines[0],
            'update_state_event_reference_count': len(update_lines),
            'update_state_event_only_declaration': len(update_lines) == 1 and '1785' in update_lines[0],
            'operation_options_uses_default_on_output': '..PackageOperationOptions::default()' in manager and 'on_output: None' in operations,
            'install_control_applying_initialized_false': 'applying: false,' in manager,
            'no_applying_true_assignment': 'applying: true' not in manager,
            'dependencies_last_fallback_present': 'dependencies.keys().last().cloned()' in manager,
            'manager_no_git_transport_reference': greps['git_transport_manager_references']['exit'] == 1,
            'no_overridden_application': greps['overridden_application']['exit'] == 1,
            'no_dynamic_config_ledger_assignments': greps['config_ledger_dynamic_assignments']['exit'] == 1,
            'no_package_resolution_refresh': greps['package_resolution_refresh']['exit'] == 1,
            'hmr_references': greps['hmr_production_composition']['stdout'],
        },
        'greps': {k: {'exit': v['exit'], 'stdout': v['stdout'], 'stderr': v['stderr']} for k, v in greps.items()},
    }
    (OUT / 'static' / 'static-analysis.json').write_text(json.dumps(analysis, indent=2, sort_keys=True) + '\n')
    print(json.dumps({'generated_at': generated, 'facts': analysis['facts']}, indent=2, sort_keys=True))


if __name__ == '__main__':
    main()
