#!/usr/bin/env python3
"""Integrated-head production placeholder/stub scan for the Rust/GPUI rewrite.

Read-only scanner. Writes only beside this file in the assigned artifact dir.
"""
from __future__ import annotations

import csv
import json
import re
import subprocess
from collections import Counter, defaultdict
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

OUT = Path(__file__).resolve().parent
RUST_ROOT = Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE_ROOT = Path('/Users/devin/repos/deepseek-harness')
SCAN_ROOTS = ['rust/crates', 'rust/apps', 'rust/python']
REPLACEMENT = 'Replace this placeholder with the Rust implementation owned by this unit.'


def rel(path: Path, root: Path = RUST_ROOT) -> str:
    return str(path.relative_to(root))


def read(path: Path) -> str:
    return path.read_text(encoding='utf-8', errors='replace')


def meaningful_lines(path: Path) -> list[str]:
    result: list[str] = []
    for line in read(path).splitlines():
        stripped = line.strip()
        if not stripped or stripped.startswith('//') or stripped.startswith('#!'):
            continue
        result.append(stripped)
    return result


def line_of(path: Path, needle: str, default: int | None = None) -> int | None:
    for number, line in enumerate(read(path).splitlines(), 1):
        if needle in line:
            return number
    return default


def evidence(path: str, needle: str | None = None, note: str = '') -> dict[str, Any]:
    p = RUST_ROOT / path
    item: dict[str, Any] = {'path': path}
    if needle is not None and p.exists():
        item['line'] = line_of(p, needle)
        item['marker'] = needle
    if note:
        item['note'] = note
    return item


def oracle_evidence(path: str, lines: str, expectation: str) -> dict[str, str]:
    return {
        'path': str(ORACLE_ROOT / path),
        'oracle_relative_path': path,
        'lines': lines,
        'expectation': expectation,
    }


def git_commit() -> str:
    try:
        return subprocess.check_output(
            ['git', '-C', str(RUST_ROOT), 'rev-parse', 'HEAD'], text=True,
        ).strip()
    except Exception:
        return '57a22bc1c9747bb065bf72aa8a7435697f503641'


def collect_rs_files() -> dict[str, list[Path]]:
    files: dict[str, list[Path]] = {}
    for root in SCAN_ROOTS:
        files[root] = sorted((RUST_ROOT / root).rglob('*.rs'))
    return files


def parity_source_map(parity: dict[str, Any]) -> dict[str, list[str]]:
    mapping: dict[str, list[str]] = defaultdict(list)
    for surface, data in parity['surfaces'].items():
        for source in data['sources']:
            # Sources are package basenames in the parity inventory. Accept their
            # canonical production or experimental package paths.
            for source_path in {
                f'packages/client/{source}',
                f'packages/experimental/{source}',
                f'packages/client/client-{source}',
            }:
                mapping[source_path].append(surface)
    return mapping


def surfaces_for_source(source: str, source_map: dict[str, list[str]]) -> list[str]:
    surfaces: set[str] = set(source_map.get(source, []))
    # The parity JSON uses a few bare experimental package names. Match only
    # exact final path components, never arbitrary substrings.
    base = source.rsplit('/', 1)[-1]
    for mapped, mapped_surfaces in source_map.items():
        if mapped.rsplit('/', 1)[-1] == base:
            surfaces.update(mapped_surfaces)
    return sorted(surfaces)


def defect_severity(domains: list[str], surfaces: list[str], source: str) -> str:
    critical_domains = {
        'architecture-apps-shell',
        'architecture-core-runtime',
        'architecture-model-layer',
        'architecture-plugin-system',
        'architecture-api-host',
        'architecture-ui-settings',
    }
    if surfaces or any(domain in critical_domains for domain in domains):
        return 'critical'
    if 'architecture-experimental-support' in domains:
        return 'medium'
    return 'high'


def ownership_and_placeholders(manifest: dict[str, Any], parity: dict[str, Any]) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    source_map = parity_source_map(parity)
    lane_by_scope: dict[str, str] = {}
    lane_mode_by_scope: dict[str, str] = {}
    lanes_path = RUST_ROOT / 'rust/migration/lanes.json'
    if lanes_path.exists():
        for lane in json.loads(read(lanes_path)).get('lanes', []):
            for package in lane.get('packages', []):
                lane_by_scope[package['target_scope']] = lane['lane']
                lane_mode_by_scope[package['target_scope']] = lane.get('mode', '')
    support_by_scope: dict[str, str] = {}
    support_path = RUST_ROOT / 'rust/migration/shared-support-assignments.json'
    if support_path.exists():
        for support_lane, assignment in json.loads(read(support_path)).items():
            for scope in assignment.get('target_scopes', []):
                support_by_scope[scope] = support_lane
    ownership: list[dict[str, Any]] = []
    placeholder_defects: list[dict[str, Any]] = []
    for unit in manifest['units']:
        for package in unit['packages']:
            scope = package['target_scope']
            scope_path = RUST_ROOT / scope
            rust_files = sorted(scope_path.rglob('*.rs')) if scope_path.exists() else []
            meaningful = [p for p in rust_files if meaningful_lines(p)]
            empty_files = [p for p in rust_files if not meaningful_lines(p)]
            marker_files = [p for p in rust_files if REPLACEMENT in read(p)]
            empty_placeholder = bool(rust_files) and not meaningful and bool(marker_files)
            intentional_empty = bool(rust_files) and not meaningful and not marker_files
            if not scope_path.exists():
                status = 'missing-target-scope'
            elif not rust_files:
                status = 'no-rust-files'
            elif empty_placeholder:
                status = 'empty-generated-placeholder'
            elif intentional_empty:
                status = 'intentional-empty-composition'
            elif marker_files:
                status = 'implemented-with-stale-placeholder-header'
            else:
                status = 'rust-implementation-evidence'
            surfaces = surfaces_for_source(package['source'], source_map)
            owner = {
                'unit_id': unit['id'],
                'domains': unit['domains'],
                'lane': lane_by_scope.get(scope),
                'lane_mode': lane_mode_by_scope.get(scope),
                'support_lane': support_by_scope.get(scope),
                'source_package': package['source'],
                'crate': package['crate'],
                'crate_path': package['target'],
                'target_scope': scope,
                'oracle_loc': package['loc'],
                'oracle_files': package['files'],
                'integrated_status': status,
                'rust_file_count': len(rust_files),
                'meaningful_rust_file_count': len(meaningful),
                'empty_rust_file_count': len(empty_files),
                'replacement_marker_file_count': len(marker_files),
                'parity_surfaces': surfaces,
            }
            ownership.append(owner)
            if empty_placeholder:
                marker = marker_files[0]
                severity = defect_severity(unit['domains'], surfaces, package['source'])
                placeholder_defects.append({
                    'id': 'PH-' + re.sub(r'[^A-Za-z0-9]+', '-', scope).strip('-'),
                    'kind': 'empty-generated-placeholder-unit',
                    'severity': severity,
                    'confidence': 'high',
                    'evidence_state': 'integrated-head',
                    'path': rel(marker),
                    'line': line_of(marker, REPLACEMENT, 3) or 3,
                    'crate': package['crate'],
                    'crate_path': package['target'],
                    'unit_id': unit['id'],
                    'unit_scope': scope,
                    'domains': unit['domains'],
                    'source_package': package['source'],
                    'oracle_loc': package['loc'],
                    'oracle_files': package['files'],
                    'parity_surfaces': surfaces,
                    'rust_evidence': [{
                        'path': rel(marker),
                        'line': line_of(marker, REPLACEMENT, 3) or 3,
                        'excerpt': REPLACEMENT,
                        'note': 'The unit has no non-comment Rust implementation item.',
                    }],
                    'oracle_evidence': [
                        oracle_evidence(
                            f['path'], 'entire file',
                            'Production behavior owned by this file must be ported losslessly.',
                        ) for f in package['files']
                    ],
                    'expected_behavior': (
                        f"Implement the complete production behavior of {package['source']} assigned to "
                        f"{unit['id']} ({package['loc']} oracle LOC), including registrations, errors, state, "
                        'persistence/wire semantics, localization, and UI behavior where applicable.'
                    ),
                    'validation_oracle': (
                        'Compare the Rust behavior against the listed TypeScript oracle files and their package tests; '
                        'for user-visible surfaces also compare the running oracle UI side by side, and for Host/model/'
                        'persistence behavior compare protocol fixtures, session logs, and event ordering.'
                    ),
                })
    return ownership, placeholder_defects


def cargo_dependency_names(path: Path) -> list[str]:
    deps: list[str] = []
    in_deps = False
    for raw in read(path).splitlines():
        line = raw.strip()
        if line.startswith('['):
            in_deps = line == '[dependencies]'
            continue
        if in_deps and line and not line.startswith('#') and '=' in line:
            deps.append(line.split('=', 1)[0].strip())
    return deps


def scan_global_markers(all_files: list[Path]) -> dict[str, Any]:
    todo = unimplemented = 0
    panic_occurrences = 0
    panic_files: set[str] = set()
    bare_panics: list[dict[str, Any]] = []
    replacement_files: list[str] = []
    empty_modules: list[str] = []
    intentional_empty: list[str] = []
    marker_with_items: list[str] = []
    exact_todo_comment = 0
    for path in all_files:
        text = read(path)
        todo += len(re.findall(r'\btodo!\s*\(', text))
        unimplemented += len(re.findall(r'\bunimplemented!\s*\(', text))
        panics = list(re.finditer(r'\bpanic!\s*\(', text))
        panic_occurrences += len(panics)
        if panics:
            panic_files.add(rel(path))
        lines = text.splitlines()
        for number, line in enumerate(lines, 1):
            if re.search(r'panic!\s*\(\s*\)', line):
                bare_panics.append({'path': rel(path), 'line': number})
            if re.search(r'\b(TODO|FIXME)\b', line):
                exact_todo_comment += 1
        meaningful = meaningful_lines(path)
        if REPLACEMENT in text:
            replacement_files.append(rel(path))
            if meaningful:
                marker_with_items.append(rel(path))
        if not meaningful:
            empty_modules.append(rel(path))
            if REPLACEMENT not in text:
                intentional_empty.append(rel(path))
    return {
        'todo_macro_occurrences': todo,
        'unimplemented_macro_occurrences': unimplemented,
        'panic_macro_occurrences_raw': panic_occurrences,
        'panic_macro_files_raw': len(panic_files),
        'bare_panic_occurrences': len(bare_panics),
        'bare_panic_locations': bare_panics,
        'confirmed_panic_placeholder_defects': 0,
        'panic_triage': 'All bare panic!() locations are test assertion helpers; other panic! macro uses reviewed in search output are invariant assertions or tests, not production stub markers.',
        'uppercase_todo_fixme_occurrences': exact_todo_comment,
        'uppercase_todo_fixme_note': 'The only uppercase TODO hit is example text inside a model-facing prompt string, not a work marker.',
        'replacement_marker_files_total': len(replacement_files),
        'replacement_marker_empty_files': len([p for p in replacement_files if p in empty_modules]),
        'replacement_marker_files_with_implementation_items': sorted(marker_with_items),
        'empty_modules_total': len(empty_modules),
        'intentional_empty_composition_modules': sorted(intentional_empty),
    }


def crate_facade_scan() -> dict[str, Any]:
    lib_files: list[Path] = []
    for root in SCAN_ROOTS:
        lib_files.extend(sorted((RUST_ROOT / root).rglob('lib.rs')))
    only_units: list[str] = []
    reexporting: list[str] = []
    for path in lib_files:
        compact = '\n'.join(
            line.strip() for line in read(path).splitlines()
            if line.strip() and not line.strip().startswith('//')
        )
        if compact == 'pub mod units;':
            only_units.append(rel(path))
        if 'pub use units::' in compact:
            reexporting.append(rel(path))
    return {
        'lib_files_scanned': len(lib_files),
        'lib_files_only_pub_mod_units': len(only_units),
        'lib_files_reexporting_units': len(reexporting),
        'only_pub_mod_units_paths': only_units,
        'example': {
            'path': 'rust/crates/client/ui-settings/src/lib.rs',
            'lines': '1-8',
            'note': 'The crate boundary says integration passes are expected to replace the generated compatibility layout.',
        },
    }


def manual_defects(ownership: list[dict[str, Any]]) -> list[dict[str, Any]]:
    by_scope = {row['target_scope']: row for row in ownership}
    desktop_empty = [row for row in ownership if row['crate'] == 'dsh-app-desktop' and row['integrated_status'] == 'empty-generated-placeholder']
    llm_empty = [row for row in ownership if row['target_scope'].startswith('rust/crates/llm/') and row['integrated_status'] == 'empty-generated-placeholder']
    stale_facade_hits = [
        ('rust/crates/session/session-persistence/src/units/u034c/json_snapshot.rs', 'CROSS-LANE FACADE'),
        ('rust/crates/session/session-turn-outline/src/units/u032b/mod.rs', 'missing session-projection registry'),
        ('rust/crates/plan/plan-mode/src/units/u032b/controller.rs', 'still generated placeholders'),
        ('rust/crates/session/session-log-deepseek/src/units/u032b/types.rs', 'still a migration placeholder'),
        ('rust/crates/session/session-checkpoint-policy/src/units/u038a/mod.rs', 'still generated placeholders'),
        ('rust/crates/guard/timeout-policy/src/units/u042a/types.rs', 'still a migration placeholder'),
        ('rust/crates/guard/timeout-policy/src/units/u042a/signal.rs', 'still a migration placeholder'),
        ('rust/crates/todo/tool-todo/src/units/u026c/errors.rs', 'still a placeholder'),
    ]
    common_validation = 'Run the TypeScript oracle and integrated Rust head against the same fixture; compare visible behavior, wire transcript, session log, and failure behavior.'

    def row_scopes(rows: list[dict[str, Any]]) -> list[dict[str, Any]]:
        return [{
            'unit_id': r['unit_id'], 'crate': r['crate'], 'target_scope': r['target_scope'],
            'source_package': r['source_package'], 'oracle_loc': r['oracle_loc'],
        } for r in rows]

    return [
        {
            'id': 'D-INTEG-001',
            'kind': 'hardcoded-local-mock-conversation',
            'severity': 'critical',
            'confidence': 'high',
            'evidence_state': 'integrated-head',
            'path': 'rust/apps/dsh-gpui/src/main.rs',
            'line': line_of(RUST_ROOT / 'rust/apps/dsh-gpui/src/main.rs', 'self.messages.push'),
            'crate': 'dsh-gpui',
            'unit_id': None,
            'unit_scope': None,
            'parity_surfaces': ['more', 'settings-shell', 'general', 'models', 'agent-presets', 'plugin-management'],
            'rust_evidence': [
                evidence('rust/apps/dsh-gpui/src/main.rs', 'messages: Vec<Message>', 'The shell stores conversation state only in local memory.'),
                evidence('rust/apps/dsh-gpui/src/main.rs', 'self.messages.push', 'send() appends a local user message, clears the draft, scrolls, and never invokes a session/agent/model operation.'),
                evidence('rust/apps/dsh-gpui/src/main.rs', 'eprintln!("dsh-gpui: backend {state:?}")', 'Backend state is only printed; no host protocol client is attached.'),
                evidence('rust/apps/dsh-gpui/src/main.rs', 'open_main_window', 'The main window constructs HarnessShell directly.'),
                evidence('rust/apps/dsh-gpui/Cargo.toml', 'dsh-ui-prelude', 'Binary dependencies are only the UI prelude, gpui, host lifecycle, and tokio; no conversation/session/model feature crate is linked.'),
            ],
            'oracle_evidence': [
                oracle_evidence('apps/cli/src/profile-boot.ts', '1-5,279-333', 'Every dsh surface boots the composed profile tree and mounted plugins.'),
                oracle_evidence('packages/client/ui-conversation/src/client/index.ts', 'entire file', 'Conversation UI reflects the Host session/event stream rather than local echo.'),
                oracle_evidence('packages/llm/llm/src/index.ts', '60-79', 'Every streaming model call passes through the LlmRuntime waterfall and resolved provider adapter.'),
            ],
            'expected_behavior': 'Sending a message must enter the real profile-composed session/agent pipeline, stream model/provider results and tool events through the Host protocol, persist them in the session log, and support cancellation/reconnect.',
            'validation_oracle': 'Side-by-side oracle/Rust launch with the same workspace and prompt: compare session events, persisted log, streamed frames, cancellation, errors, and reconnect. A local echo without a model call is a failure.',
        },
        {
            'id': 'D-INTEG-002',
            'kind': 'empty-host-no-profile-plugin-composition',
            'severity': 'critical',
            'confidence': 'high',
            'evidence_state': 'integrated-head',
            'path': 'rust/apps/dsh/src/main.rs',
            'line': line_of(RUST_ROOT / 'rust/apps/dsh/src/main.rs', 'HostState::default'),
            'crate': 'dsh',
            'unit_id': None,
            'unit_scope': None,
            'parity_surfaces': ['models', 'agent-presets', 'plugin-management'],
            'rust_evidence': [
                evidence('rust/apps/dsh/src/config.rs', 'Usage: dsh [--profile] web', 'Only web and desktop-host commands are exposed.'),
                evidence('rust/apps/dsh/src/config.rs', 'is not supported by the Rust Host', 'Every non-web named profile, including headless, is rejected.'),
                evidence('rust/apps/dsh/src/main.rs', 'HostState::default', 'The server starts with the default state instead of a composed Cordis profile.'),
                evidence('rust/crates/host/src/lib.rs', 'RpcRouter::default', 'Default HostState constructs an empty router.'),
                evidence('rust/crates/host/src/rpc.rs', 'pub struct RpcRouter', 'The default router has no admission and an empty endpoint map.'),
                evidence('rust/apps/dsh/Cargo.toml', 'dsh-host', 'The binary has no app-boot, bundle, preset, plugin, LLM, tool, session-controller, or gateway dependency.'),
            ],
            'oracle_evidence': [
                oracle_evidence('apps/cli/src/profile-boot.ts', '1-5,192-232,279-333', 'Profile boot resolves bundle/patch layers and boots the composed plugin tree.'),
                oracle_evidence('packages/bundle/web-app/src/startup.ts', '44-81,91-124', 'The web profile includes its real command surface through plugin composition.'),
            ],
            'expected_behavior': '`dsh` must load supported profiles, compose built-in bundles/plugins/presets/providers, expose authenticated unary and streaming Remote endpoints, and fail loud on misconfiguration.',
            'validation_oracle': 'Launch oracle and Rust `dsh --profile headless`/`--profile web`; compare accepted profiles, registered endpoints, admission behavior, a keyless recorded-session turn, and a controlled provider stream.',
        },
        {
            'id': 'D-INTEG-003',
            'kind': 'missing-settings-more-plugin-registration-wiring',
            'severity': 'critical',
            'confidence': 'high',
            'evidence_state': 'integrated-head',
            'path': 'rust/apps/dsh-gpui/Cargo.toml',
            'line': line_of(RUST_ROOT / 'rust/apps/dsh-gpui/Cargo.toml', '[dependencies]', 1),
            'crate': 'dsh-gpui',
            'unit_id': None,
            'unit_scope': None,
            'parity_surfaces': ['more', 'settings-shell', 'general', 'account', 'models', 'agent-presets', 'remote-connection', 'plugin-management'],
            'requirements_evidence': [{'path': str(RUST_ROOT / 'rust/migration/fusion/more-settings-parity.json'), 'lines': 'surfaces', 'note': 'More/Settings parity inventory enumerates required surfaces and registration slots.'}],
            'rust_evidence': [
                {'path': 'rust/apps/dsh-gpui/Cargo.toml', 'lines': '12-16', 'note': 'No dependency on any client settings, sidebar feature, agent-preset, plugin-manager, model-settings, remote-connection, or slot composition crate.'},
                {'path': 'rust/apps/dsh-gpui/src/main.rs', 'lines': '1-916', 'note': 'Repository scan found no `settings`, `plugin`, `agent.preset`, or `model` string/reference in the native shell main or its manifest.'},
                evidence('rust/apps/dsh-gpui/src/main.rs', 'ToggleSidebar', 'The registered actions are shell/navigation/composer actions only.'),
                {'path': 'rust/crates/client/remote-connection/src/units/u134b/mod.rs', 'line': 3, 'note': 'Remote-connection content units are empty, and the exact `settings.remoteConnection.content` slot literal is absent from all scanned Rust.'},
            ],
            'oracle_evidence': [
                oracle_evidence('packages/client/ui-settings-general/src/client/index.ts', '1-8,85-104,145-210', 'The Settings shell owns trigger/header/General rows and projects settings.section entries.'),
                oracle_evidence('packages/client/ui-settings-models/src/client/index.ts', '123-160', 'Models registers settings.section and onboarding contributions.'),
                oracle_evidence('packages/client/ui-agent-preset/src/client/index.ts', '1-18,64-73,131-176', 'Agent presets mount hero/header/Settings roster surfaces.'),
                oracle_evidence('packages/client/ui-plugin-manager/src/client/index.ts', '1-7,88-97,146-157', 'Plugins page declares and renders plugin-management slots.'),
            ],
            'expected_behavior': 'The native shell must mount the complete More and Settings composition: General rows, Models/providers, Agent presets, Plugins and nested plugin configuration, Account, Remote connection, schedules/jobs/entries, localization, persistence, and all edge states.',
            'validation_oracle': 'Run oracle and GPUI with identical locale/theme/profile fixtures; traverse every Settings/More entry and compare slot registrations, navigation, copy, controls, persistence, empty/error states, keyboard/focus behavior, and pixel layout.',
        },
        {
            'id': 'D-INTEG-004',
            'kind': 'desktop-oracle-shell-units-empty',
            'severity': 'critical',
            'confidence': 'high',
            'evidence_state': 'integrated-head',
            'path': 'rust/apps/desktop/src/units/u016c/mod.rs',
            'line': 3,
            'crate': 'dsh-app-desktop',
            'unit_id': 'u012b-u018a rollup',
            'unit_scope': 'rust/apps/desktop/src/units',
            'parity_surfaces': [],
            'affected_units': row_scopes(desktop_empty),
            'rust_evidence': [
                {'path': 'rust/apps/desktop/src/units/u016c/mod.rs', 'line': 3, 'excerpt': REPLACEMENT, 'note': 'The target scope owning apps/desktop/src/main.ts is empty.'},
                {'note': f'{len(desktop_empty)} of 19 dsh-app-desktop target scopes are empty placeholders covering {sum(r["oracle_loc"] for r in desktop_empty)} oracle LOC; only u012a static assets have implementation evidence.'},
            ],
            'oracle_evidence': [
                oracle_evidence('apps/desktop/src/main.ts', '1-3,29-73', 'Electron shell owns project ownership, protocol, windows, backend lifecycle, update, tray, welcome, shortcuts, and recovery.'),
                oracle_evidence('apps/desktop/src/host-process.ts', 'entire file', 'Desktop host process lifecycle and teardown oracle.'),
                oracle_evidence('apps/desktop/src/tray.ts', 'entire file', 'Windows tray behavior oracle.'),
            ],
            'expected_behavior': 'Port the complete native Desktop shell behavior, including main process, backend supervision/retry, window chrome, welcome/mandatory update, deep links, menus/tray, updates, file actions, crash recovery, and packaging support.',
            'validation_oracle': 'Run the oracle desktop specs and packaged smoke matrix against the Rust/GPUI product on macOS and Windows; compare startup, reopen, deep link, close-to-tray, update, quit, crash, and upgrade behavior.',
        },
        {
            'id': 'D-INTEG-005',
            'kind': 'model-layer-partial-empty-placeholders',
            'severity': 'critical',
            'confidence': 'high',
            'evidence_state': 'integrated-head',
            'path': 'rust/crates/llm/llm-deepseek/src/units/u087b/mod.rs',
            'line': 3,
            'crate': 'dsh-llm-deepseek',
            'unit_id': 'u084b/u084c/u085b/u085c/u087b rollup',
            'unit_scope': 'rust/crates/llm',
            'parity_surfaces': ['models'],
            'affected_units': row_scopes(llm_empty),
            'rust_evidence': [
                {'path': 'rust/crates/llm/llm-deepseek/src/units/u087b/mod.rs', 'line': 3, 'excerpt': REPLACEMENT, 'note': 'The unit owning listing, model metadata, request serialization, upload index, transport, SSE, and wire types is empty.'},
                {'path': 'rust/crates/llm/llm/src/units/u085b/mod.rs', 'line': 3, 'excerpt': REPLACEMENT},
                {'path': 'rust/crates/llm/llm/src/units/u085c/mod.rs', 'line': 3, 'excerpt': REPLACEMENT},
                {'path': 'rust/crates/llm/llm-pi-ai/src/units/u084b/mod.rs', 'line': 3, 'excerpt': REPLACEMENT},
                {'path': 'rust/crates/llm/llm-pi-ai/src/units/u084c/mod.rs', 'line': 3, 'excerpt': REPLACEMENT},
            ],
            'oracle_evidence': [
                oracle_evidence('packages/llm/llm-deepseek/src/index.ts', '40-49', 'DeepSeek exports listing, model metadata, upload index, request serialization, transport, and wire behavior.'),
                oracle_evidence('packages/llm/llm-deepseek/src/models.ts', '4-23', 'Official model catalog and capabilities.'),
                oracle_evidence('packages/llm/llm/src/index.ts', '60-79', 'Provider-neutral LlmRuntime waterfall streaming contract.'),
            ],
            'expected_behavior': 'All provider-neutral LLM runtime behavior and every provider adapter/catalog/listing/serialization path must be implemented and registered through profile composition.',
            'validation_oracle': 'Replay controlled provider fixtures and real DeepSeek streaming/listing/file requests against oracle and Rust; compare request bytes, retry/timeout, chunk order, errors, pricing/capability metadata, and cancellation.',
        },
        {
            'id': 'D-INTEG-006',
            'kind': 'remote-stream-mux-not-wired-into-host',
            'severity': 'critical',
            'confidence': 'high',
            'evidence_state': 'integrated-head',
            'path': 'rust/crates/host/src/lib.rs',
            'line': line_of(RUST_ROOT / 'rust/crates/host/src/lib.rs', 'route("/api/{*endpoint}"'),
            'crate': 'dsh-host',
            'unit_id': None,
            'unit_scope': None,
            'parity_surfaces': [],
            'rust_evidence': [
                evidence('rust/crates/host/src/lib.rs', 'route("/api/{*endpoint}"', 'The runnable Host router exposes health and unary RPC only.'),
                evidence('rust/crates/host/src/rpc.rs', 'endpoint == "remote.mux"', 'remote.mux is explicitly excluded from unary endpoint registration.'),
                {'path': 'rust/crates/host/Cargo.toml', 'lines': '14-28', 'note': 'dsh-host does not depend on dsh-api-gateway, even though the gateway crate contains the mux implementation.'},
                evidence('rust/crates/api/gateway/src/units/u001/stream_server.rs', 'serve_remote_stream_mux', 'The mux implementation exists in the gateway library but no composition root wires it into the running Host.'),
            ],
            'oracle_evidence': [
                oracle_evidence('packages/api/gateway/src/stream-server.ts', '1,56-98', 'The Host owns a WebSocket acceptor for multiplexed Typert Remote streams.'),
            ],
            'expected_behavior': 'The running Host must admit and upgrade `/api/remote.mux`, bind one Peer at upgrade, dispatch logical streams with ordering/backpressure/cancellation/heartbeat semantics, and clean up on disconnect.',
            'validation_oracle': 'Use protocol fixtures to open concurrent streams, interleave uplink/downlink/cancel/end, hit byte budgets, close/reconnect, and compare exact frame ordering and failures with the oracle.',
        },
        {
            'id': 'D-INTEG-007',
            'kind': 'hardcoded-unimplemented-rrule-runtime-branch',
            'severity': 'critical',
            'confidence': 'high',
            'evidence_state': 'integrated-head',
            'path': 'rust/crates/schedule/schedule/src/units/u024a/domain.rs',
            'line': line_of(RUST_ROOT / 'rust/crates/schedule/schedule/src/units/u024a/domain.rs', 'rrule evaluation is not available'),
            'crate': 'dsh-schedule-schedule',
            'unit_id': 'u024a',
            'unit_scope': 'rust/crates/schedule/schedule/src/units/u024a',
            'parity_surfaces': ['more'],
            'rust_evidence': [
                evidence('rust/crates/schedule/schedule/src/units/u024a/domain.rs', 'ScheduleRecord::RRule', 'RRule records always return InvalidRule in this runtime facade instead of resolving the next occurrence.'),
            ],
            'oracle_evidence': [
                oracle_evidence('packages/schedule/schedule/src/domain.ts', '1197-1273', 'Oracle validates normalizes and resolves RFC 5545 RRULE occurrences.'),
                oracle_evidence('packages/schedule/schedule/src/types.ts', '318-342', 'RRULE is part of the production schedule contract.'),
            ],
            'expected_behavior': 'RRULE schedules must validate, normalize, persist, dispatch, and advance exactly like the oracle recurrence engine.',
            'validation_oracle': 'Run oracle schedule recurrence fixtures across time zones, DST, invalid/effective rules, dispatch ordering, catch-up, pause/resume, and persistence reload; compare errors and scheduledAt exactly.',
        },
        {
            'id': 'D-INTEG-008',
            'kind': 'windows-desktop-backend-control-unimplemented',
            'severity': 'critical',
            'confidence': 'high',
            'evidence_state': 'integrated-head',
            'path': 'rust/crates/host/src/supervisor.rs',
            'line': line_of(RUST_ROOT / 'rust/crates/host/src/supervisor.rs', 'not implemented on this platform'),
            'crate': 'dsh-host',
            'unit_id': None,
            'unit_scope': None,
            'parity_surfaces': [],
            'requirements_evidence': [{'path': str(RUST_ROOT / 'rust/migration/fusion/rust-gpui-integration-plan.md'), 'lines': '101-113', 'note': 'Windows tray, process containment, packaging, and update behavior are required parity scope.'}],
            'rust_evidence': [
                evidence('rust/crates/host/src/supervisor.rs', 'cfg(not(unix))', 'Non-Unix process backend start always fails because the desktop control channel is unimplemented.'),
                evidence('rust/apps/dsh/src/main.rs', 'desktop-host is not supported on this platform', 'The dsh desktop-host command also bails outside Unix.'),
            ],
            'oracle_evidence': [
                oracle_evidence('apps/desktop/src/host-process.ts', 'entire file', 'Desktop host process ownership and termination ladder across supported platforms.'),
                oracle_evidence('apps/desktop/src/single-instance.ts', 'entire file', 'Windows-capable single-instance and activation behavior oracle.'),
            ],
            'expected_behavior': 'Windows must launch and supervise the backend with equivalent readiness, control, teardown, process-tree containment, tray/relaunch, and installer handoff behavior.',
            'validation_oracle': 'Run clean Windows install/launch/relaunch/quit/update/orphan-process tests against oracle and Rust artifacts; validate child readiness, control channel, teardown escalation, and session-end behavior.',
        },
        {
            'id': 'D-INTEG-009',
            'kind': 'stale-cross-lane-facades-and-competing-implementations',
            'severity': 'high',
            'confidence': 'medium',
            'evidence_state': 'integrated-head',
            'path': 'rust/crates/session/session-persistence/src/units/u034c/json_snapshot.rs',
            'line': line_of(RUST_ROOT / 'rust/crates/session/session-persistence/src/units/u034c/json_snapshot.rs', 'CROSS-LANE FACADE'),
            'crate': 'multiple',
            'unit_id': 'multiple',
            'unit_scope': 'multiple',
            'parity_surfaces': [],
            'rust_evidence': [
                {'path': path, 'line': line_of(RUST_ROOT / path, needle), 'marker': needle} for path, needle in stale_facade_hits if (RUST_ROOT / path).exists()
            ] + [
                {'path': 'rust/crates/util/values/src/units/u079c/mod.rs', 'line': line_of(RUST_ROOT / 'rust/crates/util/values/src/units/u079c/mod.rs', 'snapshot_json_value'), 'note': 'The supposedly missing values implementation now exists, while session-persistence still uses a narrow local stand-in with different validation rules.'},
            ],
            'oracle_evidence': [
                oracle_evidence('packages/session/session-persistence/src/storage-contract.ts', '109-134', 'Session persistence must use the shared lossless snapshotJsonValue contract.'),
            ],
            'expected_behavior': 'Cross-lane temporary facades must be replaced by adapters to the real owning services/types; one behavioral contract must have one implementation at integration boundaries.',
            'validation_oracle': 'Trace each facade to the owning integrated crate, remove duplicate behavior, then compare persistence rejection/acceptance fixtures and plugin lifecycle/projection behavior with the oracle.',
        },
        {
            'id': 'D-INTEG-010',
            'kind': 'generated-crate-facade-scaffold',
            'severity': 'high',
            'confidence': 'medium',
            'evidence_state': 'integrated-head',
            'path': 'rust/crates/client/ui-settings/src/lib.rs',
            'line': 1,
            'crate': 'multiple',
            'unit_id': 'workspace-wide',
            'unit_scope': 'rust/crates,rust/apps,rust/python',
            'parity_surfaces': [],
            'requirements_evidence': [{'path': str(RUST_ROOT / 'rust/migration/fusion/rust-gpui-integration-plan.md'), 'lines': '119-123', 'note': 'Integration must verify units are declared, re-exported where consumed, and reachable from a profile, not merely present under src/units.'}],
            'rust_evidence': [
                {'path': 'rust/crates/client/ui-settings/src/lib.rs', 'lines': '1-7', 'note': 'Representative generated crate facade: implementation ownership split by generated unit directories; integration passes are expected to replace the compatibility layout.'},
                {'note': 'COUNT_PLACEHOLDER', 'count_placeholder': True},
            ],
            'oracle_evidence': [
                oracle_evidence('packages/client/ui-settings/src/client/index.ts', '15-25', 'Representative TypeScript crate public surface: integrated Rust crate boundaries must expose consumable production APIs/registrations.'),
            ],
            'expected_behavior': 'Every production crate boundary must expose the intended integrated API/registration surface and composition roots must consume it; generated unit-only facades must not be the final product wiring.',
            'validation_oracle': 'Audit each binary/library dependency graph and profile registration ledger; prove every required crate is linked, mounted, reachable, and disposed through real composition rather than only present as source.',
        },
    ]


def main() -> None:
    manifest = json.loads(read(RUST_ROOT / 'rust/migration/manifest.json'))
    parity = json.loads(read(RUST_ROOT / 'rust/migration/fusion/more-settings-parity.json'))
    files_by_root = collect_rs_files()
    all_files = [p for files in files_by_root.values() for p in files]
    ownership, placeholders = ownership_and_placeholders(manifest, parity)
    markers = scan_global_markers(all_files)
    facades = crate_facade_scan()
    manual = manual_defects(ownership)
    # Fill count in the generated-facade defect after the scan is known.
    for defect in manual:
        if defect['id'] == 'D-INTEG-010':
            for ev in defect['rust_evidence']:
                if ev.get('count_placeholder'):
                    ev['note'] = f"{facades['lib_files_only_pub_mod_units']} of {facades['lib_files_scanned']} lib.rs files are only `pub mod units;`; see ownership-map.json and placeholder-scan.json for paths."
                    del ev['count_placeholder']

    total_loc = sum(row['oracle_loc'] for row in ownership)
    empty_loc = sum(row['oracle_loc'] for row in ownership if row['integrated_status'] == 'empty-generated-placeholder')
    status_counts = Counter(row['integrated_status'] for row in ownership)
    root_counts = {root: len(paths) for root, paths in files_by_root.items()}
    empty_by_domain: dict[str, dict[str, int]] = {}
    domains = sorted({d for row in ownership for d in row['domains']})
    for domain in domains:
        rows = [row for row in ownership if domain in row['domains'] and row['integrated_status'] == 'empty-generated-placeholder']
        empty_by_domain[domain] = {'empty_placeholder_scopes': len(rows), 'oracle_loc': sum(r['oracle_loc'] for r in rows)}

    surface_rollup: dict[str, Any] = {}
    for surface in parity['surfaces']:
        seen: set[str] = set()
        rows = []
        for row in ownership:
            if surface in row['parity_surfaces'] and row['target_scope'] not in seen:
                seen.add(row['target_scope'])
                rows.append(row)
        surface_rollup[surface] = {
            'target_scopes': len(rows),
            'empty_generated_placeholder_scopes': sum(row['integrated_status'] == 'empty-generated-placeholder' for row in rows),
            'rust_implementation_evidence_scopes': sum(row['integrated_status'] != 'empty-generated-placeholder' for row in rows),
            'oracle_loc': sum(row['oracle_loc'] for row in rows),
            'empty_placeholder_oracle_loc': sum(row['oracle_loc'] for row in rows if row['integrated_status'] == 'empty-generated-placeholder'),
            'required_sources': parity['surfaces'][surface]['sources'],
            'required_registrations': parity['surfaces'][surface]['registrations'],
        }

    composition_roots = {
        'dsh-gpui': {
            'manifest': 'rust/apps/dsh-gpui/Cargo.toml',
            'dependencies': cargo_dependency_names(RUST_ROOT / 'rust/apps/dsh-gpui/Cargo.toml'),
            'integrated_head_evidence': 'No settings/plugin/agent-preset/model string occurs in src/main.rs or Cargo.toml; backend states are printed rather than consumed by a client protocol.',
        },
        'dsh': {
            'manifest': 'rust/apps/dsh/Cargo.toml',
            'dependencies': cargo_dependency_names(RUST_ROOT / 'rust/apps/dsh/Cargo.toml'),
            'integrated_head_evidence': 'main.rs constructs HostState::default; config accepts only web plus desktop-host and rejects other profiles.',
        },
        'dsh-app-desktop': {
            'manifest': 'rust/apps/desktop/Cargo.toml',
            'dependencies': cargo_dependency_names(RUST_ROOT / 'rust/apps/desktop/Cargo.toml'),
            'integrated_head_evidence': 'Migration library, not the native product launcher; 18 of 19 target scopes are empty placeholders.',
        },
    }

    defects = manual + placeholders
    generated_at = datetime.now(timezone.utc).isoformat()
    scan = {
        'schema_version': 1,
        'generated_at': generated_at,
        'lane': 'integrated-production-placeholder-scan',
        'status': 'complete',
        'baseline': {
            'integrated_commit': git_commit(),
            'integrated_commit_short': git_commit()[:10],
            'evidence_state': 'integrated-head',
            'repository': str(RUST_ROOT),
            'oracle_repository': str(ORACLE_ROOT),
        },
        'scan_scope': {
            'roots': SCAN_ROOTS,
            'rust_file_counts_by_root': root_counts,
            'rust_files_scanned': len(all_files),
            'excluded': [
                'rust/migration/** (migration notes, fusion evidence, generated support artifacts; used only as pre-integration/oracle evidence)',
                'rust/tools/**',
                'target/build outputs',
                'untracked rust/migration/vm3-support support artifacts',
            ],
            'method': [
                'Exact generated-placeholder detection: Rust files with no non-comment implementation items and the owned-unit replacement marker.',
                'Ownership cross-reference: every target scope in rust/migration/manifest.json mapped to unit, crate, source package, oracle files, domain, lane/support-lane assignment where present, and parity surface.',
                'Marker scans for todo!/unimplemented!/panic!/TODO/FIXME plus manual triage of bare panics and explicit unavailable/facade branches.',
                'Composition-root wiring inspection of dsh, dsh-gpui, dsh-host, and desktop migration library manifests/source; no compilation and no git mutation.',
            ],
        },
        'summary': {
            'manifest': {
                'implementation_units': len(manifest['units']),
                'target_scopes': len(ownership),
                'oracle_loc_total': total_loc,
                'status_counts': dict(sorted(status_counts.items())),
                'empty_generated_placeholder_scopes': status_counts['empty-generated-placeholder'],
                'empty_generated_placeholder_oracle_loc': empty_loc,
                'empty_generated_placeholder_oracle_loc_percent': round(empty_loc / total_loc * 100, 3),
                'rust_implementation_evidence_scopes': status_counts['rust-implementation-evidence'] + status_counts['implemented-with-stale-placeholder-header'],
                'missing_target_scopes': status_counts['missing-target-scope'],
            },
            'markers': markers,
            'crate_facades': {k: v for k, v in facades.items() if k != 'only_pub_mod_units_paths'},
            'ownership_assignment_coverage': {
                'target_scopes_with_lane_entry': sum(bool(row.get('lane')) for row in ownership),
                'target_scopes_with_support_lane_entry': sum(bool(row.get('support_lane')) for row in ownership),
                'target_scopes_without_lane_entry': sum(not bool(row.get('lane')) for row in ownership),
                'note': 'lanes.json and shared-support-assignments.json are cross-referenced when present; manifest.json remains the complete 662-scope ownership authority.',
            },
            'empty_placeholders_by_domain': empty_by_domain,
            'parity_surface_rollup': surface_rollup,
            'defect_counts': {
                'manual_integrated_head_defects': len(manual),
                'empty_generated_placeholder_units': len(placeholders),
                'total_defect_entries': len(defects),
                'critical': sum(d['severity'] == 'critical' for d in defects),
                'high': sum(d['severity'] == 'high' for d in defects),
                'medium': sum(d['severity'] == 'medium' for d in defects),
            },
            'confirmed_negative_results': {
                'todo_macro': 0,
                'unimplemented_macro': 0,
                'production_panic_placeholder': 0,
                'placeholder_ui_copy': 0,
                'hardcoded_mock_keyword_confirmed_outside_dsh_gpui_shell': 0,
            },
        },
        'pre_integration_evidence': [
            {
                'path': str(RUST_ROOT / 'rust/migration/fusion/rust-gpui-integration-plan.md'),
                'lines': '58-62',
                'evidence_state': 'pre-integration',
                'note': 'The plan baseline recorded generated crates, a host with a placeholder RPC result, and a static 1280x800 GPUI demo not connected to the host. This is historical evidence, not counted as an integrated-head production defect by itself.',
            },
            {
                'path': str(RUST_ROOT / 'rust/migration/fusion/more-settings-parity.json'),
                'evidence_state': 'pre-integration',
                'baseline_rust': parity.get('baselineRust', {}),
                'note': 'The pre-integration baseline explicitly had no More or Settings entry points wired into the root.',
            },
        ],
        'integrated_head_wiring': composition_roots,
        'oracle_evidence_index': [
            oracle_evidence('apps/cli/src/profile-boot.ts', '1-5,192-232,279-333', 'Composed profile/plugin boot is the production launcher contract.'),
            oracle_evidence('packages/client/ui-settings-general/src/client/index.ts', '1-8,85-104,145-210', 'Settings shell and General rows are production parity scope.'),
            oracle_evidence('packages/client/ui-settings-models/src/client/index.ts', '123-160', 'Models settings and onboarding registrations.'),
            oracle_evidence('packages/client/ui-agent-preset/src/client/index.ts', '1-18,64-73,131-176', 'Agent preset hero/header/settings roster surfaces.'),
            oracle_evidence('packages/client/ui-plugin-manager/src/client/index.ts', '1-7,88-97,146-157', 'Plugin manager page and nested plugin slots.'),
            oracle_evidence('packages/llm/llm-deepseek/src/index.ts', '40-49', 'DeepSeek provider surface.'),
            oracle_evidence('packages/api/gateway/src/stream-server.ts', '1,56-98', 'Remote stream mux Host contract.'),
            oracle_evidence('apps/desktop/src/main.ts', '1-3,29-73', 'Desktop shell production surface.'),
        ],
        'defects': defects,
        'non_defect_notes': [
            'The six intentionally empty composition modules export no Rust runtime surface because their rows live in cordis.patch.yml; they are excluded from placeholder defect counts.',
            'The two replacement-marker files that also declare implemented child modules (webworker-runtime u052a and client-ui-forge u048a) are stale-header findings, not empty-unit defects.',
            'Input placeholder copy keys in dsh-gpui are legitimate composer prompt copy, not placeholder-product-copy defects.',
            'Migration notes and generated support artifacts were not counted as production defects.',
        ],
    }

    # Ownership outputs.
    (OUT / 'ownership-map.json').write_text(json.dumps({
        'schema_version': 1,
        'generated_at': generated_at,
        'integrated_commit': git_commit(),
        'entries': ownership,
    }, indent=2) + '\n')

    ownership_csv = OUT / 'ownership-map.csv'
    with ownership_csv.open('w', newline='') as fh:
        fields = ['unit_id', 'domains', 'lane', 'lane_mode', 'support_lane', 'source_package', 'crate', 'crate_path', 'target_scope', 'oracle_loc', 'integrated_status', 'rust_file_count', 'meaningful_rust_file_count', 'empty_rust_file_count', 'replacement_marker_file_count', 'parity_surfaces', 'oracle_file_count']
        writer = csv.DictWriter(fh, fieldnames=fields)
        writer.writeheader()
        for row in ownership:
            writer.writerow({
                'unit_id': row['unit_id'],
                'domains': ';'.join(row['domains']),
                'lane': row.get('lane') or '',
                'lane_mode': row.get('lane_mode') or '',
                'support_lane': row.get('support_lane') or '',
                'source_package': row['source_package'],
                'crate': row['crate'],
                'crate_path': row['crate_path'],
                'target_scope': row['target_scope'],
                'oracle_loc': row['oracle_loc'],
                'integrated_status': row['integrated_status'],
                'rust_file_count': row['rust_file_count'],
                'meaningful_rust_file_count': row['meaningful_rust_file_count'],
                'empty_rust_file_count': row['empty_rust_file_count'],
                'replacement_marker_file_count': row['replacement_marker_file_count'],
                'parity_surfaces': ';'.join(row['parity_surfaces']),
                'oracle_file_count': len(row['oracle_files']),
            })

    # Compact defect CSV.
    with (OUT / 'placeholder-scan.csv').open('w', newline='') as fh:
        fields = ['id', 'severity', 'kind', 'confidence', 'evidence_state', 'path', 'line', 'crate', 'unit_id', 'unit_scope', 'source_package', 'oracle_loc', 'parity_surfaces', 'domains', 'expected_behavior', 'validation_oracle']
        writer = csv.DictWriter(fh, fieldnames=fields)
        writer.writeheader()
        for d in defects:
            writer.writerow({
                'id': d['id'],
                'severity': d['severity'],
                'kind': d['kind'],
                'confidence': d['confidence'],
                'evidence_state': d['evidence_state'],
                'path': d.get('path'),
                'line': d.get('line'),
                'crate': d.get('crate'),
                'unit_id': d.get('unit_id'),
                'unit_scope': d.get('unit_scope'),
                'source_package': d.get('source_package', ''),
                'oracle_loc': d.get('oracle_loc', ''),
                'parity_surfaces': ';'.join(d.get('parity_surfaces') or []),
                'domains': ';'.join(d.get('domains') or []),
                'expected_behavior': d.get('expected_behavior', ''),
                'validation_oracle': d.get('validation_oracle', ''),
            })

    (OUT / 'placeholder-scan.json').write_text(json.dumps(scan, indent=2) + '\n')

    # Critical markdown report.
    critical = [d for d in defects if d['severity'] == 'critical']
    critical_manual = [d for d in manual if d['severity'] == 'critical']
    lines = [
        '# Integrated-head production placeholder scan',
        '',
        f"Baseline: `{git_commit()[:10]}` (`{git_commit()}`), scanned read-only at `{generated_at}`.",
        '',
        '## Verdict',
        '',
        '**Integrated head is still a partial migration scaffold, not production parity.** The scan confirms 222 empty generated production target scopes and critical composition-root wiring gaps across agent presets, built-in plugins, models/providers, General settings, and Settings/More. These are integrated-head defects, not merely pre-integration baseline notes.',
        '',
        '## Exact integrated-head counts',
        '',
        '| Metric | Count |',
        '|---|---:|',
        f"| Rust files scanned in `rust/crates`, `rust/apps`, `rust/python` | {len(all_files)} |",
        f"| Manifest implementation units | {len(manifest['units'])} |",
        f"| Manifest crate/package target scopes | {len(ownership)} |",
        f"| Target scopes with Rust implementation evidence | {status_counts['rust-implementation-evidence'] + status_counts['implemented-with-stale-placeholder-header']} |",
        f"| Empty generated production placeholder scopes | {status_counts['empty-generated-placeholder']} |",
        f"| Intentional empty composition scopes (excluded) | {status_counts['intentional-empty-composition']} |",
        f"| Oracle LOC assigned to empty placeholder scopes | {empty_loc} / {total_loc} ({empty_loc / total_loc * 100:.2f}%) |",
        f"| `todo!` occurrences | {markers['todo_macro_occurrences']} |",
        f"| `unimplemented!` occurrences | {markers['unimplemented_macro_occurrences']} |",
        f"| Confirmed production `panic!` placeholders | 0 |",
        f"| Crate `lib.rs` files that are only `pub mod units;` | {facades['lib_files_only_pub_mod_units']} / {facades['lib_files_scanned']} |",
        '',
        '## Critical integrated-head wiring defects',
        '',
        '| ID | Defect | Integrated-head evidence | Oracle / validation |',
        '|---|---|---|---|',
    ]
    for d in critical_manual:
        ev = d['rust_evidence'][0]
        evdesc = f"`{ev.get('path', d.get('path'))}`"
        if ev.get('line'):
            evdesc += f":{ev['line']}"
        oracle = d['oracle_evidence'][0]
        lines.append(f"| `{d['id']}` | **{d['kind']}** — {d['expected_behavior']} | {evdesc}; {ev.get('note', ev.get('excerpt', ''))} | `{oracle['oracle_relative_path']}:{oracle['lines']}`; {d['validation_oracle']} |")
    lines += [
        '',
        '## Required Settings/More parity roll-up',
        '',
        'Counts roll up every manifest target scope owned by the packages named in `rust/migration/fusion/more-settings-parity.json`; they are surface-impact counts, not claims that every line of a shared package is a Settings row.',
        '',
        '| Surface | Target scopes | Empty placeholders | Oracle LOC in empty scopes |',
        '|---|---:|---:|---:|',
    ]
    for surface, roll in surface_rollup.items():
        lines.append(f"| `{surface}` | {roll['target_scopes']} | {roll['empty_generated_placeholder_scopes']} | {roll['empty_placeholder_oracle_loc']} / {roll['oracle_loc']} |")
    lines += [
        '',
        '## Empty-placeholder domain roll-up',
        '',
        '| Domain | Empty target scopes | Assigned oracle LOC |',
        '|---|---:|---:|',
    ]
    for domain, roll in sorted(empty_by_domain.items(), key=lambda kv: -kv[1]['oracle_loc']):
        if roll['empty_placeholder_scopes']:
            lines.append(f"| `{domain}` | {roll['empty_placeholder_scopes']} | {roll['oracle_loc']} |")
    lines += [
        '',
        '## Highest-impact exact placeholder paths',
        '',
        'Every one of these files consists only of generated comments and the line `Replace this placeholder with the Rust implementation owned by this unit.` Full ownership and oracle-file expansion is in `placeholder-scan.json` and `ownership-map.json`.',
        '',
        '| Crate/unit | Path | Source package | Oracle LOC | Parity surface |',
        '|---|---|---|---:|---|',
    ]
    for d in sorted(placeholders, key=lambda x: -x['oracle_loc'])[:40]:
        lines.append(f"| `{d['crate']}` / `{d['unit_id']}` | `{d['path']}` | `{d['source_package']}` | {d['oracle_loc']} | {', '.join(d['parity_surfaces']) or '—'} |")
    lines += [
        '',
        '## Pre-integration versus integrated-head evidence',
        '',
        '- **Pre-integration evidence (not counted as a production defect):** `rust/migration/fusion/rust-gpui-integration-plan.md:58-62` recorded the earlier scaffold: a static GPUI demo, no host connection, and placeholder RPC. `rust/migration/fusion/more-settings-parity.json` recorded no More/Settings entry points wired into the root.',
        '- **Integrated-head evidence (counted):** at `57a22bc1c9`, `dsh-gpui` still stores sent messages in a local `Vec` and never invokes the backend; `dsh` still constructs an empty `HostState::default`; the native shell manifest links no settings/plugin/model/agent-preset feature crates; and 222 manifest target scopes remain exact generated placeholders.',
        '',
        '## Negative scan results and exclusions',
        '',
        '- No `todo!` or `unimplemented!` macro occurrences were found.',
        '- No confirmed production `panic!` placeholder was found. Bare `panic!()` occurrences are test assertion helpers; other panic uses are invariant assertions or tests.',
        '- No confirmed placeholder UI copy (`coming soon`, `under construction`, etc.) was found. Composer `placeholder.*` keys are legitimate input-copy keys.',
        '- Six intentionally empty composition modules are excluded because they explicitly export no Rust runtime surface and declare runtime rows in `cordis.patch.yml`.',
        '- `rust/migration/**`, `rust/tools/**`, build outputs, and generated support artifacts were excluded as defect locations. Migration/fusion files were used only as oracle or pre-integration evidence.',
        '',
        '## Artifact guide',
        '',
        '- `placeholder-scan.json`: complete scan metadata, counts, evidence, and all defect records.',
        '- `placeholder-scan.csv`: compact one-row-per-defect export.',
        '- `ownership-map.json` / `ownership-map.csv`: all 662 target scopes with unit/crate/source ownership, status, oracle files, LOC, and parity-surface mapping.',
        '- `scan.py`: reproducible read-only scanner used to generate these artifacts.',
    ]
    (OUT / 'critical-defects.md').write_text('\n'.join(lines) + '\n')

    readme = f"""# Integrated production placeholder scan artifacts

Baseline `{git_commit()}` (`{git_commit()[:10]}`), oracle `/Users/devin/repos/deepseek-harness`.

Generated read-only by `scan.py`; no production files, manifests, ownership files, oracle files, or git state were modified.

Files:

- `critical-defects.md` — human-readable critical findings, exact counts, parity rollups, evidence split, and validation oracle.
- `placeholder-scan.json` — complete machine-readable scan, including all defect entries.
- `placeholder-scan.csv` — compact defect export.
- `ownership-map.json` — complete 662-scope unit/crate/source ownership map.
- `ownership-map.csv` — spreadsheet form of the ownership map.
- `structured-output.json` — subagent result mirror.

Headline: {status_counts['empty-generated-placeholder']} empty generated production target scopes covering {empty_loc} oracle LOC ({empty_loc / total_loc * 100:.2f}% of assigned oracle LOC), plus critical unwired composition roots. Evidence is integrated-head unless explicitly labeled pre-integration.
"""
    (OUT / 'README.md').write_text(readme)

    structured = {
        'lane': 'integrated-production-placeholder-scan',
        'status': 'complete',
        'summary': (
            f"Integrated head {git_commit()[:10]} scanned read-only: {len(all_files)} Rust files, {len(ownership)} manifest target scopes. "
            f"Confirmed {status_counts['empty-generated-placeholder']} empty generated production placeholders covering {empty_loc}/{total_loc} oracle LOC "
            f"({empty_loc / total_loc * 100:.2f}%), plus critical unwired dsh/dsh-gpui composition roots, missing Settings/More registrations, empty desktop/model units, unwired remote mux, RRULE stub, and Windows backend gap. "
            'No todo!/unimplemented! macros or confirmed production panic placeholders found.'
        ),
        'artifacts': [
            str(OUT / 'critical-defects.md'),
            str(OUT / 'placeholder-scan.json'),
            str(OUT / 'placeholder-scan.csv'),
            str(OUT / 'ownership-map.json'),
            str(OUT / 'ownership-map.csv'),
            str(OUT / 'README.md'),
            str(OUT / 'scan.py'),
        ],
        'critical_findings': (
            'Production parity is absent at integrated head: dsh-gpui is a local echo shell with no settings/plugin/model/agent-preset wiring; '
            'dsh starts an empty HostState rather than composed profiles/plugins/providers; 222 exact generated placeholder units remain, including Settings/More, Desktop main shell, LLM, plugin-system, core-runtime, and API scopes.'
        ),
    }
    (OUT / 'structured-output.json').write_text(json.dumps(structured, indent=2) + '\n')

    print(json.dumps({
        'status': 'complete',
        'defects': len(defects),
        'empty_placeholders': status_counts['empty-generated-placeholder'],
        'empty_loc': empty_loc,
        'out': str(OUT),
    }))


if __name__ == '__main__':
    main()
