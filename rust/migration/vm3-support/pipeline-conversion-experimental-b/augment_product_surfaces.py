#!/usr/bin/env python3
"""Augment conversion-quality artifacts with product-surface parity accounting.

This read-only validation pass inspects assigned rewrite target scopes and oracle
source/tests. It never edits production implementation or pipeline files.
"""
from __future__ import annotations

import csv
import json
import os
import re
from collections import Counter
from pathlib import Path

ARTIFACT_DIR = Path(__file__).resolve().parent
REWRITE = Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
LANE = 'experimental-b'
TMP = Path('/tmp/ts2rust-validation-experimental-b')


def read_json(path: Path):
    return json.loads(path.read_text(encoding='utf-8'))


def write_json(path: Path, value):
    path.write_text(json.dumps(value, indent=2) + '\n', encoding='utf-8')


def pct(num, den):
    return round((num / den) * 100, 2) if den else 100.0


def inspect_scope(target_scope: str):
    base = REWRITE / target_scope
    if not base.exists():
        return {'status': 'missing', 'files': 0, 'bytes': 0, 'todo_invocations': 0, 'placeholder_marker': False}
    files = []
    marker = False
    todo = 0
    size = 0
    for dirpath, _, filenames in os.walk(base):
        for filename in filenames:
            path = Path(dirpath) / filename
            files.append(path)
            size += path.stat().st_size
            try:
                text = path.read_text(encoding='utf-8')
            except Exception:
                continue
            if filename == 'mod.rs' and 'Replace this placeholder with the Rust implementation owned by this unit.' in text:
                marker = True
            todo += len(re.findall(r'\btodo!\s*\(|\bunimplemented!\s*\(', text))
    if len(files) == 1 and marker:
        status = 'placeholder-only'
    elif marker:
        status = 'placeholder-marker-with-content'
    else:
        status = 'content-present'
    return {'status': status, 'files': len(files), 'bytes': size, 'todo_invocations': todo, 'placeholder_marker': marker}


def oracle_line(path: str, line: int):
    try:
        snippet = (ORACLE / path).read_text(encoding='utf-8').splitlines()[line - 1].strip()
    except Exception:
        snippet = ''
    return {'path': path, 'line': line, 'snippet': snippet[:180]}


def rewrite_line(path: str, line: int):
    try:
        snippet = (REWRITE / path).read_text(encoding='utf-8').splitlines()[line - 1].strip()
    except Exception:
        snippet = ''
    return {'path': path, 'line': line, 'snippet': snippet[:180]}


def existing(paths):
    return [p for p in paths if (ORACLE / p).exists()]


def main():
    quality_path = ARTIFACT_DIR / 'conversion-quality.json'
    unhandled_path = ARTIFACT_DIR / 'unhandled-constructs.json'
    structured_path = ARTIFACT_DIR / 'structured-output.json'
    quality = read_json(quality_path)
    unhandled = read_json(unhandled_path)
    structured = read_json(structured_path)
    lanes = read_json(REWRITE / 'rust/migration/lanes.json')
    lane = next(x for x in lanes['lanes'] if x['lane'] == LANE)
    package_by_source = {p['source']: p for p in lane['packages']}
    ir = read_json(TMP / 'ts2rust-ir.json')
    ir_by_path = {f['path']: f for f in ir['files']}

    scope_info = {}
    for package in lane['packages']:
        scope_info[package['source']] = inspect_scope(package['target_scope'])

    # Extend per-package rows and CSV with production-scope status.
    for row in quality['per_package']:
        info = scope_info[row['package']]
        row['production_scope_status'] = info['status']
        row['production_scope_files'] = info['files']
        row['production_scope_bytes'] = info['bytes']
        row['production_scope_todo_invocations'] = info['todo_invocations']
        package = package_by_source[row['package']]
        extracted = [f for f in package['files'] if f in ir_by_path]
        interface_total = 0
        interface_omitted = 0
        class_members = 0
        for source in extracted:
            for decl in ir_by_path[source]['declarations']:
                if decl['kind'] == 'InterfaceDeclaration':
                    for member in decl.get('members', []):
                        interface_total += 1
                        if not (member.get('name') and member['kind'] == 'PropertySignature'):
                            interface_omitted += 1
                elif decl['kind'] == 'ClassDeclaration':
                    class_members += len(decl.get('members', []))
        row['extraction_failures'] = 0
        row['interface_members_total'] = interface_total
        row['interface_members_omitted_from_skeleton'] = interface_omitted
        row['class_members_omitted_from_skeleton'] = class_members

    csv_path = ARTIFACT_DIR / 'crate-unit-coverage.csv'
    with csv_path.open(newline='', encoding='utf-8') as fh:
        csv_rows = list(csv.DictReader(fh))
        fields = list(csv_rows[0].keys()) if csv_rows else []
    for row in csv_rows:
        info = scope_info[row['package']]
        row['production_scope_status'] = info['status']
        row['production_scope_files'] = str(info['files'])
        row['production_scope_bytes'] = str(info['bytes'])
        row['production_scope_todo_invocations'] = str(info['todo_invocations'])
        quality_row = next((x for x in quality['per_package'] if x['package'] == row['package']), {})
        for key in ('extraction_failures', 'interface_members_total', 'interface_members_omitted_from_skeleton', 'class_members_omitted_from_skeleton'):
            row[key] = str(quality_row.get(key, 0))
    extra_fields = ['production_scope_status', 'production_scope_files', 'production_scope_bytes', 'production_scope_todo_invocations', 'extraction_failures', 'interface_members_total', 'interface_members_omitted_from_skeleton', 'class_members_omitted_from_skeleton']
    fields = [f for f in fields if f not in extra_fields] + extra_fields
    with csv_path.open('w', newline='', encoding='utf-8') as fh:
        writer = csv.DictWriter(fh, fieldnames=fields)
        writer.writeheader()
        writer.writerows(csv_rows)

    status_counts = Counter(info['status'] for info in scope_info.values())

    def surface(surface_id, category, package, evidence, tests=(), snapshots=(), note=''):
        pkg = package_by_source[package]
        info = scope_info[package]
        defect = info['status'] in ('missing', 'placeholder-only', 'placeholder-marker-with-content')
        reason = {
            'missing': 'owning production target scope is missing',
            'placeholder-only': 'owning production target scope is placeholder-only',
            'placeholder-marker-with-content': 'owning production target scope still carries the placeholder marker even though content exists',
        }.get(info['status'], 'owning production target scope has content; parity still requires oracle validation')
        return {
            'surface': surface_id,
            'category': category,
            'owner_package': package,
            'crate': pkg['crate'],
            'target_scope': pkg['target_scope'],
            'production_scope_status': info['status'],
            'parity_defect': defect,
            'parity_defect_reason': reason,
            'oracle_evidence': {
                'source': [oracle_line(path, line) for path, line in evidence],
                'tests': existing(tests),
                'snapshots': [x for x in snapshots if (ORACLE / x).exists()],
            },
            'note': note,
        }

    surfaces = [
        surface('permission/auto preset review gate', 'agent preset', 'packages/experimental/auto-review', [
            ('packages/experimental/auto-review/src/index.ts', 731),
            ('packages/experimental/auto-review/src/index.ts', 746),
            ('packages/experimental/auto-review/src/index.ts', 794),
        ], [
            'packages/experimental/auto-review/tests/auto-review.spec.ts',
            'packages/experimental/auto-review/tests/auto-review.e2e.ts',
        ], ['snapshots/session/headless-auto-review', 'snapshots/web/auto-review-denial'], 'AUTO_PRESET behavior is part of the agent/permission preset surface.'),
        surface('MCP computer-use agent preset mount', 'agent preset', 'packages/experimental/cua-mcp', [
            ('packages/experimental/cua-mcp/src/server.ts', 156),
            ('packages/experimental/cua-mcp/src/server.ts', 158),
            ('packages/experimental/cua-mcp/src/server.ts', 159),
        ], [
            'packages/experimental/cua-mcp/tests/server.spec.ts',
            'packages/experimental/cua-mcp/tests/composition.spec.ts',
            'packages/experimental/cua-mcp/tests/startup.spec.ts',
        ]),
        surface('Webhook-created session agent preset', 'agent preset', 'packages/experimental/webhook', [
            ('packages/experimental/webhook/src/session.ts', 50),
            ('packages/experimental/webhook/src/session.ts', 102),
            ('packages/experimental/webhook/src/session.ts', 103),
            ('packages/experimental/webhook/src/session.ts', 116),
        ], [
            'packages/experimental/webhook/tests/session.spec.ts',
            'packages/experimental/webhook/tests/runtime.spec.ts',
        ]),
        surface('CUA detail-page default preset and execution-mode settings', 'agent preset / settings', 'packages/experimental/cua', [
            ('packages/experimental/cua/src/client/PermissionPanel.tsx', 27),
            ('packages/experimental/cua/src/client/PermissionPanel.tsx', 30),
            ('packages/experimental/cua/src/client/PermissionPanel.tsx', 33),
            ('packages/experimental/cua/src/client/mount.ts', 57),
            ('packages/experimental/cua/src/client/mount.ts', 70),
        ], [
            'packages/experimental/cua/tests/panel.client.spec.tsx',
            'packages/experimental/cua/tests/mount.client.spec.ts',
            'packages/experimental/cua/tests/permission-store.spec.ts',
        ]),
        surface('Computer Use built-in plugin bundle', 'built-in plugin', 'packages/experimental/cua-bundle', [
            ('packages/experimental/cua-bundle/cordis.patch.yml', 2),
            ('packages/experimental/cua-bundle/cordis.patch.yml', 8),
            ('packages/experimental/cua-bundle/cordis.patch.yml', 15),
        ], [
            'packages/experimental/cua-bundle/tests/platform.spec.ts',
            'packages/experimental/cua/tests/run-code-composition.spec.ts',
        ]),
        surface('Ralph built-in plugin bundle', 'built-in plugin', 'packages/experimental/ralph-bundle', [
            ('packages/experimental/ralph-bundle/cordis.patch.yml', 2),
            ('packages/experimental/ralph-bundle/cordis.patch.yml', 9),
            ('packages/experimental/ralph-bundle/cordis.patch.yml', 13),
        ], [], [], 'The bundle package currently has zero test files in the oracle checkout; this is an explicit oracle-evidence gap rather than optional scope.'),
        surface('Voice input built-in plugin bundle', 'built-in plugin', 'packages/experimental/voice-input-bundle', [
            ('packages/experimental/voice-input-bundle/cordis.patch.yml', 2),
            ('packages/experimental/voice-input-bundle/cordis.patch.yml', 5),
            ('packages/experimental/voice-input-bundle/cordis.patch.yml', 13),
        ], [
            'packages/experimental/speech-to-text/tests/service.spec.ts',
            'packages/experimental/speech-to-text/tests/configuration.spec.ts',
        ], [], 'The bundle package itself has zero test files; speech-to-text package tests are the nearest oracle evidence.'),
        surface('Stagehand native model/provider credentials', 'model/provider setting', 'packages/experimental/browser-use-stagehand-native', [
            ('packages/experimental/browser-use-stagehand-native/src/native.ts', 11),
            ('packages/experimental/browser-use-stagehand-native/src/native.ts', 13),
            ('packages/experimental/browser-use-stagehand-native/src/native.ts', 22),
            ('packages/experimental/browser-use-stagehand-native/src/native.ts', 27),
        ], [
            'packages/experimental/browser-use-stagehand-native/tests/provider.spec.ts',
            'packages/experimental/browser-use-stagehand-native/tests/native.spec.ts',
            'packages/experimental/browser-use-stagehand-native/tests/worker-client.spec.ts',
        ], ['snapshots/session/browser-use-stagehand-native']),
        surface('Auto-review session model/provider routing', 'model/provider behavior', 'packages/experimental/auto-review', [
            ('packages/experimental/auto-review/src/index.ts', 128),
            ('packages/experimental/auto-review/src/index.ts', 129),
            ('packages/experimental/auto-review/src/index.ts', 680),
            ('packages/experimental/auto-review/src/index.ts', 683),
            ('packages/experimental/auto-review/src/index.ts', 692),
        ], [
            'packages/experimental/auto-review/tests/auto-review.spec.ts',
            'packages/experimental/auto-review/tests/auto-review.e2e.ts',
        ], ['snapshots/session/headless-auto-review', 'snapshots/web/auto-review-denial']),
        surface('Statistics model/provider/compaction visibility', 'model/provider behavior', 'packages/experimental/client-ui-stats', [
            ('packages/experimental/client-ui-stats/src/client/stats-event.ts', 99),
            ('packages/experimental/client-ui-stats/src/client/stats-event.ts', 126),
            ('packages/experimental/client-ui-stats/src/client/stats-event.ts', 136),
            ('packages/experimental/client-ui-stats/src/client/stats-contract.ts', 232),
            ('packages/experimental/client-ui-stats/src/client/stats-contract.ts', 233),
        ], [
            'packages/experimental/client-ui-stats/tests/stats-metrics.client.spec.ts',
            'packages/experimental/client-ui-stats/tests/stats-plugin.client.spec.ts',
            'packages/experimental/client-ui-stats/tests/stats-view.client.spec.tsx',
        ]),
        surface('Webhook model/provider override', 'model/provider setting', 'packages/experimental/webhook', [
            ('packages/experimental/webhook/src/session.ts', 52),
            ('packages/experimental/webhook/src/session.ts', 58),
            ('packages/experimental/webhook/src/session.ts', 61),
            ('packages/experimental/webhook/src/session.ts', 69),
        ], ['packages/experimental/webhook/tests/session.spec.ts']),
        surface('Speech transcription provider/defaultProvider setting', 'model/provider setting', 'packages/experimental/speech-to-text', [
            ('packages/experimental/speech-to-text/src/index.ts', 21),
            ('packages/experimental/speech-to-text/src/index.ts', 36),
            ('packages/experimental/speech-to-text/src/index.ts', 37),
            ('packages/experimental/speech-to-text/src/index.ts', 130),
            ('packages/experimental/speech-to-text/src/index.ts', 140),
        ], [
            'packages/experimental/speech-to-text/tests/service.spec.ts',
            'packages/experimental/speech-to-text/tests/configuration.spec.ts',
        ]),
        surface('Timeline plugin-detail General settings', 'General setting / settings surface', 'packages/experimental/timeline', [
            ('packages/experimental/timeline/src/client/index.ts', 119),
            ('packages/experimental/timeline/src/client/index.ts', 122),
            ('packages/experimental/timeline/src/client/Settings.tsx', 176),
            ('packages/experimental/timeline/src/client/Settings.tsx', 181),
        ], [
            'packages/experimental/timeline/tests/settings.client.spec.tsx',
            'packages/experimental/timeline/tests/config.spec.ts',
            'packages/experimental/timeline/tests/locales.client.spec.ts',
        ]),
        surface('Forge Plugins-row worktree settings', 'settings surface', 'packages/experimental/client-ui-forge', [
            ('packages/experimental/client-ui-forge/src/client/mount.ts', 531),
            ('packages/experimental/client-ui-forge/src/client/mount.ts', 533),
            ('packages/experimental/client-ui-forge/src/client/worktree-settings-form.ts', 21),
            ('packages/experimental/client-ui-forge/src/client/worktree-settings-form.ts', 40),
        ], [
            'packages/experimental/client-ui-forge/tests/worktree-settings.client.spec.tsx',
            'packages/experimental/client-ui-forge/tests/worktree.host.spec.ts',
        ]),
        surface('Forge More menus and folded toolbar actions', 'Settings/More surface', 'packages/experimental/client-ui-forge', [
            ('packages/experimental/client-ui-forge/src/client/slots.ts', 13),
            ('packages/experimental/client-ui-forge/src/client/slots.ts', 15),
            ('packages/experimental/client-ui-forge/src/client/review-page/ReviewDetail.tsx', 140),
            ('packages/experimental/client-ui-forge/src/client/review-page/ReviewDetail.tsx', 141),
        ], [
            'packages/experimental/client-ui-forge/tests/review-detail.client.spec.tsx',
            'packages/experimental/client-ui-forge/tests/toolbar-fold.client.spec.ts',
        ]),
    ]

    # Explicit negative account for application-global General/Settings-More ownership in this lane.
    general_rx = re.compile(r'settings/general|GeneralSettings|general-settings', re.I)
    more_rx = re.compile(r'SettingsMore|settings/more|more-settings', re.I)
    negative_hits = {'application_global_general': 0, 'application_global_settings_more': 0}
    for package in lane['packages']:
        base = ORACLE / package['source']
        for dirpath, dirnames, filenames in os.walk(base):
            dirnames[:] = [d for d in dirnames if d not in ('node_modules', 'lib', 'dist')]
            for filename in filenames:
                if not filename.endswith(('.ts', '.tsx', '.json', '.yml', '.yaml')):
                    continue
                try:
                    text = (Path(dirpath) / filename).read_text(encoding='utf-8')
                except Exception:
                    continue
                negative_hits['application_global_general'] += len(general_rx.findall(text))
                negative_hits['application_global_settings_more'] += len(more_rx.findall(text))

    placeholder_rows = []
    for package in lane['packages']:
        info = scope_info[package['source']]
        if info['status'] in ('missing', 'placeholder-only', 'placeholder-marker-with-content'):
            fixture = next((x for x in quality['per_package'] if x['package'] == package['source']), {})
            oracle_tests = []
            # Recover selected tests from fixture plan when present.
            try:
                plan = read_json(ARTIFACT_DIR / 'oracle-fixture-plan.json')
                entry = next((x for x in plan['packages'] if x['package'] == package['source']), {})
                oracle_tests = entry.get('selected_reusable_tests', [])[:3]
            except Exception:
                pass
            placeholder_rows.append({
                'package': package['source'],
                'crate': package['crate'],
                'target_scope': package['target_scope'],
                'production_scope_status': info['status'],
                'production_files': info['files'],
                'production_bytes': info['bytes'],
                'placeholder_evidence': rewrite_line(package['target_scope'] + '/mod.rs', 3) if info['placeholder_marker'] else None,
                'oracle_tests': oracle_tests,
                'oracle_test_file_count': fixture.get('test_files', 0),
            })

    product_item = {
        'id': 'PRODUCTION-SCOPE-PLACEHOLDER-PARITY',
        'severity': 'critical',
        'category': 'product-surface parity defect',
        'title': 'Assigned production target scopes contain explicit placeholder markers; none of these surfaces is optional',
        'count': len(placeholder_rows),
        'denominator': len(lane['packages']),
        'percentage': pct(len(placeholder_rows), len(lane['packages'])),
        'evidence': [{
            'missing_target_scopes': status_counts.get('missing', 0),
            'placeholder_only_scopes': status_counts.get('placeholder-only', 0),
            'placeholder_marker_with_content_scopes': status_counts.get('placeholder-marker-with-content', 0),
            'content_present_scopes': status_counts.get('content-present', 0),
            'affected_scopes': placeholder_rows,
        }],
        'pipeline_evidence': 'Read-only inspection of rust/migration/lanes.json target_scope directories at rewrite baseline 4e26708c6b. Example: rust/crates/experimental/auto-review/src/units/u076a/mod.rs line 3 says "Replace this placeholder with the Rust implementation owned by this unit."',
        'impact': 'Agent preset, built-in plugin composition, model/provider, General/settings, and More-menu behavior owned by these crates cannot be accepted as migrated while the owning production unit is missing or marked placeholder.',
        'recommendation': 'Track each affected crate/unit as a parity defect, bind the listed TypeScript tests/snapshots as acceptance evidence, and remove placeholder markers only when behavior parity is demonstrated.'
    }
    unhandled['items'] = [x for x in unhandled['items'] if x.get('id') != product_item['id']]
    # Insert after the existing three critical conversion-pipeline items.
    unhandled['items'].insert(3, product_item)
    write_json(unhandled_path, unhandled)

    product_parity = {
        'requirement': 'agent presets, built-in plugins, models/providers, General settings, and Settings/More surfaces are all required parity scope; missing or placeholder production scopes are parity defects, never optional',
        'method': 'exact oracle source scan plus read-only inspection of every lanes.json target_scope directory; application-global ownership scan covers all files in assigned package trees excluding node_modules/lib/dist',
        'target_scope_status_counts': dict(status_counts),
        'placeholder_or_missing_target_scopes': len(placeholder_rows),
        'placeholder_or_missing_target_scope_pct': pct(len(placeholder_rows), len(lane['packages'])),
        'application_global_surface_scan': {
            **negative_hits,
            'interpretation': 'No application-global General settings or Settings/More owner was found in this lane. Lane-owned plugin-detail General/settings surfaces and user-facing More menus are listed explicitly below.'
        },
        'surfaces': surfaces,
        'affected_placeholder_scopes': placeholder_rows,
    }
    quality['product_surface_parity'] = product_parity
    quality['aggregate']['production_scope_status_counts'] = dict(status_counts)
    quality['aggregate']['placeholder_or_missing_target_scopes'] = len(placeholder_rows)
    quality['aggregate']['extraction_failures'] = sum(row.get('extraction_failures', 0) for row in quality['per_package'])
    quality['aggregate']['interface_members_omitted_from_skeleton'] = sum(row.get('interface_members_omitted_from_skeleton', 0) for row in quality['per_package'])
    quality['aggregate']['class_members_omitted_from_skeleton'] = sum(row.get('class_members_omitted_from_skeleton', 0) for row in quality['per_package'])
    write_json(quality_path, quality)

    fixture_plan_path = ARTIFACT_DIR / 'oracle-fixture-plan.json'
    fixture_plan = read_json(fixture_plan_path)
    fixture_plan['product_surface_oracles'] = [{
        'surface': item['surface'],
        'category': item['category'],
        'owner_package': item['owner_package'],
        'crate': item['crate'],
        'target_scope': item['target_scope'],
        'production_scope_status': item['production_scope_status'],
        'parity_defect': item['parity_defect'],
        'tests': item['oracle_evidence']['tests'],
        'snapshots': item['oracle_evidence']['snapshots'],
        'oracle_evidence_gap': len(item['oracle_evidence']['tests']) == 0 and len(item['oracle_evidence']['snapshots']) == 0,
    } for item in surfaces]
    write_json(fixture_plan_path, fixture_plan)

    critical = sum(1 for x in unhandled['items'] if x['severity'] == 'critical')
    high = sum(1 for x in unhandled['items'] if x['severity'] == 'high')
    medium = sum(1 for x in unhandled['items'] if x['severity'] == 'medium')
    low = sum(1 for x in unhandled['items'] if x['severity'] == 'low')

    readme_path = ARTIFACT_DIR / 'README.md'
    readme = readme_path.read_text(encoding='utf-8')
    readme = re.sub(r'`unhandled-constructs\.json` ranks \d+ gaps: \d+ critical, \d+ high, \d+ medium, \d+ low\.',
                    f'`unhandled-constructs.json` ranks {len(unhandled["items"])} gaps: {critical} critical, {high} high, {medium} medium, {low} low.', readme)
    product_section = f"""## Product-surface parity account

Nehal's required parity scope is explicitly included: agent presets, built-in plugins, model/provider settings, General settings, and Settings/More surfaces are **not optional** in this report. Read-only inspection of all 49 assigned `target_scope` directories found **0 missing directories**, **{status_counts.get('placeholder-only', 0)} placeholder-only scopes**, **{status_counts.get('placeholder-marker-with-content', 0)} scope with substantive files but a stale placeholder marker**, and **{status_counts.get('content-present', 0)} content-present scopes**. Under the strict product rule, **{len(placeholder_rows)}/{len(lane['packages'])} scopes ({pct(len(placeholder_rows), len(lane['packages']))}%) are parity defects** because their owning production unit is missing or placeholder-marked.

Explicitly accounted lane-owned surfaces, with owning crate/unit and oracle evidence in `conversion-quality.json` → `product_surface_parity`:

| Surface | Owning crate/unit | Production status |
|---|---|---|
"""
    for item in surfaces:
        product_section += f"| {item['surface']} | `{item['crate']}` / `{item['target_scope']}` | {item['production_scope_status']} |\n"
    product_section += f"""
No application-global `settings/general`, `GeneralSettings`, `settings/more`, or `SettingsMore` owner was found in any assigned package tree (exact regex scan hits: {negative_hits['application_global_general']} and {negative_hits['application_global_settings_more']}). The lane does own plugin-detail General/settings surfaces (Timeline, CUA, Forge worktree) and user-facing More menus (Forge), all listed above. `unhandled-constructs.json` item `PRODUCTION-SCOPE-PLACEHOLDER-PARITY` enumerates every affected crate/unit with oracle tests.

"""
    # Replace existing product section idempotently, otherwise insert before semantic risks.
    readme = re.sub(r'## Product-surface parity account\n\n.*?(?=## Semantic risk summary\n)', '', readme, flags=re.S)
    readme = readme.replace('## Semantic risk summary\n', product_section + '## Semantic risk summary\n')
    readme = readme.replace('- `ast_probe.mjs` and `analyze_conversion.py` — reproducible validation scripts used for these artifacts.', '- `ast_probe.mjs`, `analyze_conversion.py`, and `augment_product_surfaces.py` — reproducible validation scripts used for these artifacts.')
    readme_path.write_text(readme, encoding='utf-8')

    structured['summary'] = (
        'Pipeline ran successfully for 509/509 assigned code files, but extraction excludes 8 assigned CSS modules, '
        'leaves 324 relative imports to 140 existing files outside the bundle, renders no classes, drops 304 interface members, '
        'erases/corrupts complex TypeScript types, and strict product parity inspection marks 24/49 owning production target scopes as placeholder defects.'
    )
    structured['critical_findings'] = (
        'Critical: utility/tagged types are corrupted (64 utility-erased aliases; 45 long concatenated RHS); dependency closure missing '
        '(324 imports to 140 outside files); 118 classes/1215 members absent from skeletons; generator/stream semantics obscured; CSS/UI evidence incomplete; '
        'product parity scope is not optional and 24/49 target scopes carry placeholder defects, including agent preset, built-in plugin, model/provider, General/settings, and More surfaces. See unhandled-constructs.json and conversion-quality.json product_surface_parity.'
    )
    write_json(structured_path, structured)
    print(json.dumps({'productSurfaces': len(surfaces), 'placeholderAffectedScopes': len(placeholder_rows), 'statusCounts': dict(status_counts)}, indent=2))


if __name__ == '__main__':
    main()
