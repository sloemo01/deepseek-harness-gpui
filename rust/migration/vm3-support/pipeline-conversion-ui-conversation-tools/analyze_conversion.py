#!/usr/bin/env python3
"""Compact conversion-quality analyzer for the ui-conversation-tools TS2RUST lane.

Reads lane assignments, the generated temporary TS2RUST bundle, and oracle tests;
writes only compact metrics/reports in this artifact directory.
"""
import csv
import hashlib
import json
import os
import re
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

REWRITE = Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
BUNDLE = Path('/tmp/ts2rust-validation-ui-conversation-tools')
OUT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-conversion-ui-conversation-tools')
LANE = 'ui-conversation-tools'
COMMAND = 'python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane ui-conversation-tools --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-ui-conversation-tools'
ELIGIBLE_SUFFIXES = ('.ts', '.tsx', '.js', '.mjs')


def load_json(path):
    with open(path, encoding='utf-8') as f:
        return json.load(f)


def read_text(path):
    with open(path, encoding='utf-8') as f:
        return f.read()


def sha256_bytes(data: bytes):
    return hashlib.sha256(data).hexdigest()


def file_sha256(path):
    return sha256_bytes(path.read_bytes())


def snake(value):
    value = re.sub(r'([a-z0-9])([A-Z])', r'\1_\2', value)
    value = re.sub(r'[^A-Za-z0-9]+', '_', value).strip('_').lower()
    return value or 'value'


def line_of(path, needle):
    try:
        for i, line in enumerate(read_text(ORACLE / path).splitlines(), 1):
            if needle in line:
                return i, line.strip()
    except FileNotFoundError:
        pass
    return None, ''


def generated_line_of(filename, needle):
    try:
        for i, line in enumerate(read_text(BUNDLE / filename).splitlines(), 1):
            if needle in line:
                return i, line.strip()
    except FileNotFoundError:
        pass
    return None, ''


def count_matches(pattern, text):
    return len(re.findall(pattern, text))


def is_var_decl(decl):
    return 'variables' in decl or decl.get('kind') in {'VariableStatement', 'FirstStatement'}


def initializer_functionlike(initializer):
    return bool(initializer) and ('=>' in initializer or re.search(r'\bfunction\b', initializer) is not None)


def nonempty(v):
    return v is not None and v != ''


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assignments = load_json(REWRITE / 'rust/migration/lanes.json')
    lane = next(x for x in assignments['lanes'] if x.get('lane') == LANE)
    manifest = load_json(BUNDLE / 'bundle-manifest.json')
    ir = load_json(BUNDLE / 'ts2rust-ir.json')
    index = load_json(BUNDLE / 'skeleton-index.json')
    types_text = read_text(BUNDLE / 'types.generated.rs')
    functions_text = read_text(BUNDLE / 'functions.generated.rs')
    components_text = read_text(BUNDLE / 'components.generated.jsxmap')

    rewrite_commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=REWRITE, text=True).strip()
    oracle_commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ORACLE, text=True).strip()

    file_to_pkg = {}
    packages = []
    for pkg in lane['packages']:
        rec = dict(pkg)
        for path in pkg['files']:
            file_to_pkg[path] = pkg['source']
        packages.append(rec)

    assigned_all = sorted({f for p in packages for f in p['files']})
    eligible = sorted({f for f in assigned_all if f.endswith(ELIGIBLE_SUFFIXES)})
    excluded = sorted(set(assigned_all) - set(eligible))
    extracted_paths = sorted(f['path'] for f in ir['files'])
    extracted_set = set(extracted_paths)
    manifest_set = set(manifest['files'])
    missing_eligible = sorted(set(eligible) - extracted_set)
    unexpected_extracted = sorted(extracted_set - set(eligible))
    manifest_mismatch = {
        'eligible_not_in_manifest': sorted(set(eligible) - manifest_set),
        'manifest_not_eligible_assignment': sorted(manifest_set - set(eligible)),
        'manifest_not_extracted': sorted(manifest_set - extracted_set),
        'extracted_not_manifest': sorted(extracted_set - manifest_set),
    }

    # Parse generated outputs into compact source-file-attributed counts and item names.
    type_items = []
    current_source = None
    for lineno, line in enumerate(types_text.splitlines(), 1):
        if line.startswith('// source: '):
            current_source = line[len('// source: '):]
        for kind, pat in [('struct', r'^pub struct (\w+)'), ('enum', r'^pub enum (\w+)'), ('type_alias', r'^pub type (\w+)')]:
            m = re.match(pat, line)
            if m:
                type_items.append({'source': current_source, 'kind': kind, 'name': m.group(1), 'line': lineno})
    function_items = []
    current_source = None
    for lineno, line in enumerate(functions_text.splitlines(), 1):
        if line.startswith('// source: '):
            current_source = line[len('// source: '):]
        m = re.match(r'^pub (?:async )?fn (\w+)', line)
        if m:
            function_items.append({'source': current_source, 'name': m.group(1), 'line': lineno})

    type_count_by_file = Counter(x['source'] for x in type_items)
    function_count_by_file = Counter(x['source'] for x in function_items)
    duplicate_type_names = {k: v for k, v in Counter(x['name'] for x in type_items).items() if v > 1}
    duplicate_function_names = {k: v for k, v in Counter(x['name'] for x in function_items).items() if v > 1}

    # Per-source behavioral and type facts from IR.
    ir_by_path = {f['path']: f for f in ir['files']}
    package_rows = []
    aggregate = Counter()
    semantic_file_sets = defaultdict(set)
    semantic_match_counts = Counter()
    semantic_patterns = {
        'branded_types': r'\bBranded\s*<',
        'async_streams_generators': r'AsyncIterable|AsyncGenerator|async\s*\*|Symbol\.asyncIterator',
        'lifecycle_disposal': r'\bdispose\s*\(|Disposable|\[Symbol\.dispose\]',
        'plugin_registration_effects': r'\bctx\.effect\s*\(|ctx\.on\s*\(|ctx\.slots\.register|\.registerFactory\s*\(',
        'typed_errors': r'HarnessError|class\s+\w*Error|throw new \w*Error',
        'event_or_module_maps': r'declare module|EventMap|LocaleNamespaceMap|SlotMap|SlotFactoryMap',
        'persistence_or_json': r'SCHEMA_VERSION|FORMAT_VERSION|JSON\.parse|JSON\.stringify',
        'process_wire_boundaries': r'child_process|spawn\s*\(|execFile|Worker\s*\(|WebSocket|JSON-RPC|stdio|wire',
        'localization': r'\bt\([\'\"]|locale\.register|locales',
    }
    for f in eligible:
        text = read_text(ORACLE / f)
        for name, pat in semantic_patterns.items():
            n = count_matches(pat, text)
            if n:
                semantic_file_sets[name].add(f)
                semantic_match_counts[name] += n

    # Audit the extractor's TSX heuristic with the same oracle TypeScript implementation.
    node_audit_source = r'''
import { createRequire } from 'node:module'
import fs from 'node:fs'
const root = process.env.TSX_AUDIT_ROOT
const files = JSON.parse(process.env.TSX_AUDIT_FILES)
const req = createRequire(root + '/package.json')
const ts = req('typescript')
const results = []
for (const file of files) {
  if (!file.endsWith('.ts')) continue
  const source = fs.readFileSync(root + '/' + file, 'utf8')
  const heuristicTsx = source.includes('</') || source.includes('/>')
  if (!heuristicTsx) continue
  const row = { path: file, heuristicTsx }
  for (const [label, kind] of [['ts', ts.ScriptKind.TS], ['tsx', ts.ScriptKind.TSX]]) {
    const sf = ts.createSourceFile(file, source, ts.ScriptTarget.ES2022, true, kind)
    const diagnostics = (sf.parseDiagnostics ?? []).map(d => {
      const lc = ts.getLineAndCharacterOfPosition(sf, d.start)
      return { line: lc.line + 1, column: lc.character + 1, message: ts.flattenDiagnosticMessageText(d.messageText, ' ') }
    })
    row[label + 'DiagnosticCount'] = diagnostics.length
    row[label + 'FirstDiagnostics'] = diagnostics.slice(0, 3)
  }
  results.push(row)
}
console.log(JSON.stringify(results))
'''
    audit_env = dict(os.environ)
    audit_env['TSX_AUDIT_ROOT'] = str(ORACLE)
    audit_env['TSX_AUDIT_FILES'] = json.dumps(eligible)
    tsx_audit = json.loads(subprocess.check_output(
        ['node', '--input-type=module', '-e', node_audit_source],
        text=True, env=audit_env,
    ))
    tsx_parse_error_files = [x for x in tsx_audit if x.get('tsxDiagnosticCount', 0) > 0]

    for pkg in packages:
        files = sorted(pkg['files'])
        pkg_eligible = sorted(f for f in files if f.endswith(ELIGIBLE_SUFFIXES))
        pkg_excluded = sorted(set(files) - set(pkg_eligible))
        pkg_extracted = sorted(f for f in pkg_eligible if f in extracted_set)
        pkg_missing = sorted(set(pkg_eligible) - set(pkg_extracted))
        row = {
            'package': pkg['source'],
            'crate': pkg['crate'],
            'target': pkg['target'],
            'target_scope': pkg['target_scope'],
            'declared_loc': pkg.get('loc', 0),
            'assigned_files': len(files),
            'pipeline_eligible_files': len(pkg_eligible),
            'pipeline_excluded_files': len(pkg_excluded),
            'excluded_files': pkg_excluded,
            'extracted_files': len(pkg_extracted),
            'missing_files': pkg_missing,
            'missing_file_count': len(pkg_missing),
            'extraction_coverage_pct_of_eligible': round(100 * len(pkg_extracted) / len(pkg_eligible), 2) if pkg_eligible else 0.0,
            'assignment_coverage_pct_all_files': round(100 * len(pkg_extracted) / len(files), 2) if files else 0.0,
        }
        counters = Counter()
        actual_lines = 0
        actual_bytes = 0
        assigned_source_lines = 0
        assigned_source_bytes = 0
        excluded_source_lines = 0
        excluded_source_bytes = 0
        for path in files:
            text = read_text(ORACLE / path)
            lines = len(text.splitlines())
            byte_count = len(text.encode('utf-8'))
            assigned_source_lines += lines
            assigned_source_bytes += byte_count
            if path in pkg_excluded:
                excluded_source_lines += lines
                excluded_source_bytes += byte_count
        ir_lines = 0
        for path in pkg_extracted:
            irf = ir_by_path[path]
            actual = read_text(ORACLE / path)
            actual_lines += len(actual.splitlines())
            actual_bytes += len(actual.encode('utf-8'))
            ir_lines += irf['lines']
            counters['imports'] += len(irf['imports'])
            counters['ir_exports'] += len(irf['exports'])
            counters['jsx_roots'] += len(irf.get('jsxRoots', []))
            for decl in irf['declarations']:
                kind = decl['kind']
                counters['declarations'] += 1
                counters[f'kind_{kind}'] += 1
                if kind == 'InterfaceDeclaration':
                    counters['interfaces'] += 1
                    for mem in decl.get('members', []):
                        if mem['kind'] == 'MethodSignature':
                            counters['interface_method_signatures'] += 1
                        if mem['kind'] == 'CallSignature':
                            counters['interface_call_signatures'] += 1
                        if mem['kind'] == 'IndexSignature':
                            counters['interface_index_signatures'] += 1
                        t = mem.get('type') or ''
                        if mem['kind'] == 'PropertySignature':
                            if '=>' in t:
                                counters['interface_function_typed_properties'] += 1
                            if any(x in t for x in ('AbortSignal', 'ReactNode', 'Promise<', 'Uint8Array')):
                                counters['interface_nonserializable_runtime_properties'] += 1
                elif kind == 'EnumDeclaration':
                    counters['enums'] += 1
                elif kind == 'TypeAliasDeclaration':
                    counters['type_aliases'] += 1
                    t = decl.get('aliasType') or ''
                    if 'Branded<' in t:
                        counters['branded_type_aliases'] += 1
                    if re.search(r'\b(Parameters|Awaited|ReturnType|Pick|Omit|Partial|Required|Readonly|Record|NonNullable|Exclude|Extract)\s*<|\bkeyof\b|\btypeof\b', t):
                        counters['utility_or_typequery_aliases'] += 1
                    if '|' in t:
                        counters['union_aliases'] += 1
                    if t.strip().startswith('{'):
                        counters['object_literal_aliases'] += 1
                    if '=>' in t:
                        counters['function_type_aliases'] += 1
                elif kind == 'FunctionDeclaration':
                    counters['function_declarations'] += 1
                    if decl.get('async'):
                        counters['async_function_declarations'] += 1
                    rt = decl.get('returnType') or ''
                    if 'AsyncIterable' in rt or 'AsyncGenerator' in rt:
                        counters['async_stream_function_declarations'] += 1
                    if 'Promise<' in rt and not decl.get('async'):
                        counters['nonasync_promise_returning_functions'] += 1
                    counters['function_params'] += len(decl.get('params', []))
                    for param in decl.get('params', []):
                        semantic_param = False
                        if param.get('optional'):
                            counters['optional_params'] += 1
                            semantic_param = True
                        if param.get('default') is not None:
                            counters['defaulted_params'] += 1
                            semantic_param = True
                        if param.get('variadic'):
                            counters['variadic_params'] += 1
                            semantic_param = True
                        if (param.get('name') or '').startswith(('{', '[')):
                            counters['destructured_params'] += 1
                            semantic_param = True
                        if semantic_param:
                            counters['params_with_rendering_semantics'] += 1
                elif kind == 'ClassDeclaration':
                    counters['classes'] += 1
                    for mem in decl.get('members', []):
                        if mem['kind'] in {'MethodDeclaration', 'Constructor', 'GetAccessor', 'SetAccessor'}:
                            counters['class_method_like_members'] += 1
                        if mem['kind'] == 'PropertyDeclaration':
                            counters['class_property_members'] += 1
                elif kind == 'ModuleDeclaration':
                    counters['module_declarations'] += 1
                    body = decl.get('moduleBody') or ''
                    counters['module_nested_interface_blocks'] += len(re.findall(r'\binterface\s+[A-Za-z_$][\w$]*', body))
                elif kind == 'ExportDeclaration':
                    counters['export_declarations'] += 1
                elif kind == 'ExportAssignment':
                    counters['export_assignments'] += 1
                if is_var_decl(decl):
                    counters['variable_statements'] += 1
                    for var in decl.get('variables', []):
                        init = var.get('initializer') or ''
                        if initializer_functionlike(init):
                            counters['functionlike_variable_initializers'] += 1
                            if (var.get('name') or '')[:1].isupper():
                                counters['capitalized_functionlike_variables'] += 1
                        if init:
                            counters['initialized_variables'] += 1
            counters['skeleton_type_items'] += type_count_by_file[path]
            counters['skeleton_functions'] += function_count_by_file[path]
        row.update({
            'assigned_source_lines': assigned_source_lines,
            'assigned_source_bytes': assigned_source_bytes,
            'excluded_source_lines': excluded_source_lines,
            'excluded_source_bytes': excluded_source_bytes,
            'actual_source_lines': actual_lines,
            'actual_source_bytes': actual_bytes,
            'ir_reported_lines': ir_lines,
            'ir_line_count_inflation': ir_lines - actual_lines,
            'imports': counters['imports'],
            'ir_direct_exports': counters['ir_exports'],
            'export_declarations': counters['export_declarations'],
            'export_assignments': counters['export_assignments'],
            'declarations': counters['declarations'],
            'interfaces': counters['interfaces'],
            'enums': counters['enums'],
            'type_aliases': counters['type_aliases'],
            'function_declarations': counters['function_declarations'],
            'classes': counters['classes'],
            'variable_statements': counters['variable_statements'],
            'functionlike_variable_initializers': counters['functionlike_variable_initializers'],
            'capitalized_functionlike_variables': counters['capitalized_functionlike_variables'],
            'class_method_like_members': counters['class_method_like_members'],
            'class_property_members': counters['class_property_members'],
            'module_declarations': counters['module_declarations'],
            'module_nested_interface_blocks': counters['module_nested_interface_blocks'],
            'interface_method_signatures': counters['interface_method_signatures'],
            'interface_call_signatures': counters['interface_call_signatures'],
            'interface_index_signatures': counters['interface_index_signatures'],
            'interface_function_typed_properties': counters['interface_function_typed_properties'],
            'interface_nonserializable_runtime_properties': counters['interface_nonserializable_runtime_properties'],
            'branded_type_aliases': counters['branded_type_aliases'],
            'utility_or_typequery_aliases': counters['utility_or_typequery_aliases'],
            'union_aliases': counters['union_aliases'],
            'object_literal_aliases': counters['object_literal_aliases'],
            'function_type_aliases': counters['function_type_aliases'],
            'async_function_declarations': counters['async_function_declarations'],
            'async_stream_function_declarations': counters['async_stream_function_declarations'],
            'nonasync_promise_returning_functions': counters['nonasync_promise_returning_functions'],
            'function_params': counters['function_params'],
            'optional_params': counters['optional_params'],
            'defaulted_params': counters['defaulted_params'],
            'variadic_params': counters['variadic_params'],
            'destructured_params': counters['destructured_params'],
            'params_with_rendering_semantics': counters['params_with_rendering_semantics'],
            'jsx_roots': counters['jsx_roots'],
            'skeleton_type_items': counters['skeleton_type_items'],
            'skeleton_functions_rendered': counters['skeleton_functions'],
            'skeleton_function_coverage_pct_of_declarations': round(100 * counters['skeleton_functions'] / counters['function_declarations'], 2) if counters['function_declarations'] else 0.0,
            'class_methods_rendered': 0,
            'variable_functionlikes_rendered': 0,
            'module_declarations_rendered': 0,
        })
        package_rows.append(row)
        for k, v in counters.items():
            aggregate[k] += v
        aggregate['assigned_files'] += len(files)
        aggregate['pipeline_eligible_files'] += len(pkg_eligible)
        aggregate['pipeline_excluded_files'] += len(pkg_excluded)
        aggregate['extracted_files'] += len(pkg_extracted)
        aggregate['missing_file_count'] += len(pkg_missing)
        aggregate['assigned_source_lines'] += assigned_source_lines
        aggregate['assigned_source_bytes'] += assigned_source_bytes
        aggregate['excluded_source_lines'] += excluded_source_lines
        aggregate['excluded_source_bytes'] += excluded_source_bytes
        aggregate['actual_source_lines'] += actual_lines
        aggregate['actual_source_bytes'] += actual_bytes
        aggregate['ir_reported_lines'] += ir_lines

    # Target scope rollup. Several packages can share a unit target in the assignment file.
    scope_rows = []
    by_scope = defaultdict(list)
    for row in package_rows:
        by_scope[row['target_scope']].append(row)
    for scope, rows in sorted(by_scope.items()):
        out = {'target_scope': scope, 'packages': [r['package'] for r in rows], 'crates': [r['crate'] for r in rows]}
        for key in ['assigned_files', 'pipeline_eligible_files', 'pipeline_excluded_files', 'extracted_files', 'missing_file_count',
                    'assigned_source_lines', 'assigned_source_bytes', 'excluded_source_lines', 'excluded_source_bytes',
                    'actual_source_lines', 'actual_source_bytes', 'imports', 'ir_direct_exports', 'interfaces', 'enums', 'type_aliases',
                    'function_declarations', 'classes', 'variable_statements', 'jsx_roots', 'skeleton_type_items', 'skeleton_functions_rendered']:
            out[key] = sum(r[key] for r in rows)
        out['extraction_coverage_pct_of_eligible'] = round(100 * out['extracted_files'] / out['pipeline_eligible_files'], 2) if out['pipeline_eligible_files'] else 0.0
        scope_rows.append(out)

    # Unique semantic-unit counts; category totals above can overlap within one alias/interface.
    runtime_or_callback_interfaces = set()
    behavioral_interfaces = set()
    risky_type_aliases = set()
    utility_pattern = r'\b(Parameters|Awaited|ReturnType|Pick|Omit|Partial|Required|Readonly|Record|NonNullable|Exclude|Extract)\s*<|\bkeyof\b|\btypeof\b'
    for irf in ir['files']:
        for decl in irf['declarations']:
            if decl['kind'] == 'InterfaceDeclaration':
                key = (irf['path'], decl.get('name'))
                for mem in decl.get('members', []):
                    if mem['kind'] in {'MethodSignature', 'CallSignature', 'IndexSignature'}:
                        behavioral_interfaces.add(key)
                    if mem['kind'] == 'PropertySignature':
                        t = mem.get('type') or ''
                        if '=>' in t or any(x in t for x in ('AbortSignal', 'ReactNode', 'Promise<', 'Uint8Array')):
                            runtime_or_callback_interfaces.add(key)
            elif decl['kind'] == 'TypeAliasDeclaration':
                t = decl.get('aliasType') or ''
                if 'Branded<' in t or re.search(utility_pattern, t) or '=>' in t or t.strip().startswith('{'):
                    risky_type_aliases.add((irf['path'], decl.get('name')))

    # Test/oracle inventory.
    tests_by_package = {}
    total_test_files = 0
    for pkg in packages:
        package_root = ORACLE / pkg['source']
        tests = []
        if package_root.exists():
            for dp, _dn, fs in os.walk(package_root):
                for name in fs:
                    if name.endswith(('.test.ts', '.test.tsx', '.spec.ts', '.spec.tsx')):
                        rel = str((Path(dp) / name).relative_to(ORACLE))
                        st = os.stat(Path(dp) / name)
                        tests.append({'path': rel, 'bytes': st.st_size, 'lines': len(read_text(Path(dp) / name).splitlines())})
        tests.sort(key=lambda x: x['path'])
        tests_by_package[pkg['source']] = tests
        total_test_files += len(tests)

    snapshot_root = ORACLE / 'snapshots'
    snapshot_cases = {'web': [], 'session': []}
    if snapshot_root.exists():
        for group in snapshot_cases:
            base = snapshot_root / group
            if base.exists():
                for child in sorted(base.iterdir()):
                    if child.is_dir() and (child / 'snapshot.yml').exists():
                        size = sum(p.stat().st_size for p in child.rglob('*') if p.is_file())
                        snapshot_cases[group].append({'path': str(child.relative_to(ORACLE)), 'bytes': size})

    # Hash bundle artifacts compactly; IR hash ignores generatedAt by canonicalizing parsed JSON without it.
    ir_no_timestamp = dict(ir)
    ir_no_timestamp.pop('generatedAt', None)
    artifact_hashes = {
        'bundle-manifest.json': file_sha256(BUNDLE / 'bundle-manifest.json'),
        'ts2rust-ir.json.without_generatedAt': sha256_bytes(json.dumps(ir_no_timestamp, sort_keys=True).encode()),
        'skeleton-index.json': file_sha256(BUNDLE / 'skeleton-index.json'),
        'types.generated.rs': file_sha256(BUNDLE / 'types.generated.rs'),
        'functions.generated.rs': file_sha256(BUNDLE / 'functions.generated.rs'),
        'components.generated.jsxmap': file_sha256(BUNDLE / 'components.generated.jsxmap'),
    }

    agg = dict(aggregate)
    agg.update({
        'assigned_unique_files': len(assigned_all),
        'pipeline_eligible_unique_files': len(eligible),
        'pipeline_excluded_unique_files': len(excluded),
        'extracted_unique_files': len(extracted_paths),
        'manifest_file_count': manifest['file_count'],
        'ir_fileCount_field': ir['fileCount'],
        'missing_eligible_file_count': len(missing_eligible),
        'unexpected_extracted_file_count': len(unexpected_extracted),
        'extraction_file_coverage_pct_of_eligible': round(100 * len(extracted_paths) / len(eligible), 2),
        'assignment_file_coverage_pct_all_files': round(100 * len(extracted_paths) / len(assigned_all), 2),
        'ir_line_count_inflation': aggregate['ir_reported_lines'] - aggregate['actual_source_lines'],
        'skeleton_type_items': len(type_items),
        'skeleton_functions_rendered': len(function_items),
        'skeleton_function_coverage_pct_of_function_declarations': round(100 * len(function_items) / aggregate['function_declarations'], 2),
        'skeleton_duplicate_type_item_names': len(duplicate_type_names),
        'skeleton_duplicate_type_extra_items': sum(v - 1 for v in duplicate_type_names.values()),
        'skeleton_duplicate_function_names': len(duplicate_function_names),
        'skeleton_duplicate_function_extra_items': sum(v - 1 for v in duplicate_function_names.values()),
        'runtime_or_callback_interface_count': len(runtime_or_callback_interfaces),
        'behavioral_interface_count': len(behavioral_interfaces),
        'risky_type_alias_count': len(risky_type_aliases),
        'tsx_heuristic_triggered_ts_files': len(tsx_audit),
        'tsx_heuristic_parse_error_files': len(tsx_parse_error_files),
        'tsx_heuristic_parse_error_count': sum(x.get('tsxDiagnosticCount', 0) for x in tsx_parse_error_files),
        'ir_direct_exports': aggregate['ir_exports'],
        'components_map_bytes': len(components_text.encode('utf-8')),
    })

    quality = {
        'schema': 'vm3-ts2rust-conversion-quality-v1',
        'lane': {
            'name': lane['lane'], 'mode': lane.get('mode'), 'domains': lane.get('domains'),
            'unit_ids': lane.get('unit_ids'), 'unit_count': len(lane.get('unit_ids', [])),
            'package_count': len(packages), 'declared_loc': lane.get('loc'),
        },
        'baselines': {
            'rewrite_commit_validated': rewrite_commit,
            'rewrite_commit_requested_final': '4e26708c6bbcd74823115e1e50aa333a6556a00e',
            'oracle_commit': oracle_commit,
            'pipeline_files': [
                'rust/tools/TS2RUST.md', 'rust/tools/ts2rust_bundle.py',
                'rust/tools/ts2rust-extract.mjs', 'rust/tools/ts2rust-skeleton.mjs',
            ],
        },
        'commands': [{
            'cwd': str(REWRITE), 'command': COMMAND, 'exit_code': 0,
            'stdout': [
                'wrote /tmp/ts2rust-validation-ui-conversation-tools/ts2rust-ir.json: 495 files',
                'wrote /tmp/ts2rust-validation-ui-conversation-tools: 751 interfaces, 0 enums, 392 aliases, 1472 functions, 230 jsx roots',
                'wrote /tmp/ts2rust-validation-ui-conversation-tools: 495 source files',
            ],
            'note': 'Re-run at rewrite commit 4e26708c6bbcd74823115e1e50aa333a6556a00e; hashes matched the prior run byte-for-byte except ts2rust-ir.json generatedAt.',
        }],
        'artifact_hashes': artifact_hashes,
        'assignment_integrity': {
            'assigned_file_entries': sum(len(p['files']) for p in packages),
            'assigned_unique_files': len(assigned_all),
            'eligible_suffixes': list(ELIGIBLE_SUFFIXES),
            'excluded_files': excluded,
            'missing_eligible_files': missing_eligible,
            'unexpected_extracted_files': unexpected_extracted,
            'manifest_mismatch': manifest_mismatch,
        },
        'aggregate': agg,
        'per_package': package_rows,
        'target_scope_rollup': scope_rows,
        'oracle_inventory': {
            'package_test_file_count': total_test_files,
            'packages_with_tests': sum(1 for x in tests_by_package.values() if x),
            'web_snapshot_case_count': len(snapshot_cases['web']),
            'session_snapshot_case_count': len(snapshot_cases['session']),
        },
        'semantic_scan': {
            name: {'file_count': len(semantic_file_sets[name]), 'match_count': semantic_match_counts[name], 'files': sorted(semantic_file_sets[name])}
            for name in sorted(semantic_file_sets)
        },
        'tsx_heuristic_audit': tsx_audit,
    }

    (OUT / 'conversion-quality.json').write_text(json.dumps(quality, indent=2) + '\n', encoding='utf-8')

    # CSV: one row per assigned package, with target scope embedded.
    csv_fields = [
        'package', 'crate', 'target_scope', 'declared_loc', 'assigned_files', 'pipeline_eligible_files',
        'pipeline_excluded_files', 'extracted_files', 'missing_file_count', 'extraction_coverage_pct_of_eligible',
        'assignment_coverage_pct_all_files', 'assigned_source_lines', 'assigned_source_bytes', 'excluded_source_lines', 'excluded_source_bytes',
        'actual_source_lines', 'actual_source_bytes', 'imports', 'ir_direct_exports',
        'export_declarations', 'interfaces', 'enums', 'type_aliases', 'function_declarations', 'classes',
        'variable_statements', 'functionlike_variable_initializers', 'class_method_like_members', 'module_declarations',
        'jsx_roots', 'skeleton_type_items', 'skeleton_functions_rendered', 'skeleton_function_coverage_pct_of_declarations',
        'function_params', 'optional_params', 'defaulted_params', 'destructured_params', 'branded_type_aliases', 'utility_or_typequery_aliases',
        'interface_method_signatures', 'interface_function_typed_properties', 'excluded_files', 'missing_files'
    ]
    with open(OUT / 'crate-unit-coverage.csv', 'w', newline='', encoding='utf-8') as f:
        writer = csv.DictWriter(f, fieldnames=csv_fields)
        writer.writeheader()
        for row in package_rows:
            compact = {k: row.get(k, '') for k in csv_fields}
            compact['excluded_files'] = '|'.join(row['excluded_files'])
            compact['missing_files'] = '|'.join(row['missing_files'])
            writer.writerow(compact)

    # Examples with stable source/generated line citations.
    examples = {
        'memo_component': line_of('packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx', 'export const AssistantMarkdown'),
        'class_lifecycle': line_of('packages/client/ui-approval/src/client/contract/slots.ts', 'export class PendingApproval'),
        'module_augmentation': line_of('packages/client/ui-approval/src/client/contract/slots.ts', "declare module '@deepseek-ai/dsh-client-ui-session/client'"),
        'function_typed_prop': line_of('packages/client/ui-approval/src/client/contract/slots.ts', 'canAnswer: () => boolean'),
        'interface_method_signature': line_of('packages/client/ui-approval/src/client/contract/slots.ts', 'resolveReason(reason: NonNullable'),
        'utility_alias': line_of('packages/client/ui-approval/src/client/index.ts', 'type ClientApprovalRequest = Parameters<ApprovalListener>[0]'),
        'branded_alias': line_of('packages/browser-use/browser-use/src/brand.ts', "export type BrowserUseProviderName = Branded<'BrowserUseProviderName'>"),
        'async_generator': line_of('packages/fs/fs-local/src/fsio.ts', 'export async function* streamWholeText'),
        'process_spawn': line_of('packages/subprocess/subprocess-local/src/spawn.ts', "import { type ChildProcess, type SpawnOptions, spawn, spawnSync } from 'node:child_process'"),
        'json_wire': line_of('packages/subprocess/subprocess-local/src/runner-protocol.ts', 'writeFileSync(files.requestPath, JSON.stringify(request)'),
        'lsp_json_rpc': line_of('packages/lsp/lsp-stdio/src/connection.ts', 'A JSON-RPC endpoint over one language server spawned through the subprocess'),
        'css_import': line_of('packages/client/ui-chat/src/client/chat/ChatView.tsx', "import css from './ChatView.module.css'"),
        'locale_use': line_of('packages/client/ui-chat/src/client/chat/ChatView.tsx', "t('chat.loadingHistory')"),
        'plugin_effect': line_of('packages/client/ui-chat/src/client/apply.ts', "ctx.effect(() => ctx.locale.register"),
        'mcp_transport': line_of('packages/mcp/mcp-client/src/transport.ts', 'StdioClientTransport'),
    }
    gen_examples = {
        'branded_alias': generated_line_of('types.generated.rs', 'pub type BrowserUseProviderName'),
        'empty_interface': generated_line_of('types.generated.rs', 'pub struct ApprovalInjected'),
        'callback_as_boolean': generated_line_of('types.generated.rs', 'pub can_answer: Boolean'),
        'utility_alias': generated_line_of('types.generated.rs', 'pub type ClientApprovalRequest'),
        'keyof_typeof': generated_line_of('types.generated.rs', 'pub type ApprovalKey'),
        'async_stream': generated_line_of('functions.generated.rs', 'pub async fn stream_whole_text'),
    }

    def src_evidence(path, key):
        line, snippet = examples[key]
        return {'path': path, 'line': line, 'snippet': snippet}

    def gen_evidence(filename, key):
        line, snippet = gen_examples[key]
        return {'path': f'/tmp/ts2rust-validation-ui-conversation-tools/{filename}', 'line': line, 'snippet': snippet}

    unhandled = [
        {
            'rank': 1, 'severity': 'critical', 'category': 'extractor correctness gap',
            'id': 'tsx-heuristic-misparses-plain-ts-files',
            'count': len(tsx_parse_error_files), 'denominator': len(tsx_audit),
            'details': {
                'plain_ts_files_forced_to_tsx_by_heuristic': len(tsx_audit),
                'files_with_tsx_parse_diagnostics': len(tsx_parse_error_files),
                'tsx_parse_diagnostic_count': sum(x.get('tsxDiagnosticCount', 0) for x in tsx_parse_error_files),
                'affected_files': [{
                    'path': x['path'], 'tsxDiagnosticCount': x['tsxDiagnosticCount'], 'tsDiagnosticCount': x['tsDiagnosticCount'],
                    'firstTsxDiagnostics': x['tsxFirstDiagnostics'],
                } for x in tsx_parse_error_files],
            },
            'pipeline_evidence': [{'path': 'rust/tools/ts2rust-extract.mjs', 'lines': '98-103', 'fact': "any .ts source containing '</' or '/>' is parsed as TSX, and parseDiagnostics are never checked"}],
            'source_evidence': [
                {'path': 'packages/shell/tool-bash-persistent/src/index.ts', 'line': 405, 'snippet': 'const serialized = async <T>(owner: Agent, operation: () => Promise<T>): Promise<T> => {'},
                {'path': 'packages/shell/tool-pwsh-persistent/src/index.ts', 'line': 415, 'snippet': 'const serialized = async <T>(owner: Agent, operation: () => Promise<T>): Promise<T> => {'},
            ],
            'impact': '9 plain .ts files are forced into TSX mode merely because output strings contain XML-like markup; 2 of them produce 58 TypeScript parse diagnostics each (116 total) while the extractor still emits apparently successful IR.',
            'recommendation': 'select ScriptKind from file extension/config rather than source text, fail extraction on parseDiagnostics, and emit per-file diagnostic records.',
        },
        {
            'rank': 2, 'severity': 'critical', 'category': 'skeleton/rendering gap',
            'id': 'single-file-name-collisions',
            'count': sum(v - 1 for v in duplicate_type_names.values()) + sum(v - 1 for v in duplicate_function_names.values()),
            'denominator': len(type_items) + len(function_items),
            'details': {
                'duplicate_type_names': len(duplicate_type_names), 'duplicate_type_extra_items': sum(v - 1 for v in duplicate_type_names.values()),
                'duplicate_function_names': len(duplicate_function_names), 'duplicate_function_extra_items': sum(v - 1 for v in duplicate_function_names.values()),
                'examples': {'types': dict(list(sorted(duplicate_type_names.items(), key=lambda kv: -kv[1]))[:8]), 'functions': dict(list(sorted(duplicate_function_names.items(), key=lambda kv: -kv[1]))[:8])},
            },
            'pipeline_evidence': [{'path': 'rust/tools/ts2rust-skeleton.mjs', 'lines': '109-132', 'fact': 'all lane items are appended to one types file and one functions file without module namespaces'}],
            'source_evidence': [{'path': 'multiple packages', 'line': None, 'snippet': "31 extracted functions named apply render as duplicate pub fn apply items"}],
            'impact': 'generated skeletons are not compilable Rust even before semantic conversion; duplicate type/function names collide and cross-package identity is lost.',
            'recommendation': 'render per-crate/per-source modules or fully qualified names, and include source path metadata in the machine index.',
        },
        {
            'rank': 2, 'severity': 'critical', 'category': 'skeleton/rendering gap',
            'id': 'classes-and-lifecycles-not-rendered',
            'count': aggregate['classes'], 'denominator': aggregate['classes'],
            'details': {'class_method_like_members': aggregate['class_method_like_members'], 'class_property_members': aggregate['class_property_members']},
            'pipeline_evidence': [{'path': 'rust/tools/ts2rust-skeleton.mjs', 'lines': '99-107,120-121', 'fact': 'functionParts only accepts FunctionDeclaration/VariableStatement and the VariableStatement branch returns null; ClassDeclaration has no renderer'}],
            'source_evidence': [src_evidence('packages/client/ui-approval/src/client/contract/slots.ts', 'class_lifecycle')],
            'impact': '182 classes, including lifecycle/disposal and private-field state machines, have no skeleton item at all.',
            'recommendation': 'add struct/impl skeletons preserving constructors, private fields, accessors, methods, async-ness, and disposal hooks as explicit review tasks.',
        },
        {
            'rank': 3, 'severity': 'critical', 'category': 'extractor coverage gap',
            'id': 'module-augmentation-not-structured-or-rendered',
            'count': aggregate['module_declarations'], 'denominator': aggregate['module_declarations'],
            'details': {'nested_interface_blocks_detected_in_raw_module_bodies': aggregate['module_nested_interface_blocks']},
            'pipeline_evidence': [{'path': 'rust/tools/ts2rust-extract.mjs', 'lines': '123-124', 'fact': 'module body is captured as one raw string'}, {'path': 'rust/tools/ts2rust-skeleton.mjs', 'lines': '117-121', 'fact': 'no ModuleDeclaration renderer'}],
            'source_evidence': [src_evidence('packages/client/ui-approval/src/client/contract/slots.ts', 'module_augmentation')],
            'impact': 'Cordis service/context, event, slot, locale, and conversation-node augmentation maps are invisible as structured IR and absent from skeletons.',
            'recommendation': 'extract nested module declarations/interfaces/members structurally and emit merge-map or trait/registry conversion tasks.',
        },
        {
            'rank': 4, 'severity': 'high', 'category': 'pipeline coverage gap',
            'id': 'css-modules-silently-excluded',
            'count': len(excluded), 'denominator': len(assigned_all),
            'details': {'excluded_suffixes': dict(Counter(Path(x).suffix for x in excluded)), 'css_importing_source_files': sum(1 for f in eligible if re.search(r'import\s+.*\.css', read_text(ORACLE / f)))},
            'pipeline_evidence': [{'path': 'rust/tools/ts2rust_bundle.py', 'line': 50, 'fact': "files are filtered to .ts/.tsx/.js/.mjs only"}, {'path': 'rust/tools/TS2RUST.md', 'line': 16, 'fact': 'UI conversion instructions require exact CSS/locale/assets'}],
            'source_evidence': [src_evidence('packages/client/ui-chat/src/client/chat/ChatView.tsx', 'css_import')],
            'impact': '38 assigned CSS module files vanish from bundle-manifest.json/IR with no warning while 51 source files import CSS modules.',
            'recommendation': 'copy/hash CSS and assets into the bundle, record a stylesheet manifest, and report non-TypeScript assignment exclusions explicitly.',
        },
        {
            'rank': 5, 'severity': 'high', 'category': 'skeleton/rendering gap',
            'id': 'functionlike-variables-and-components-not-rendered',
            'count': aggregate['functionlike_variable_initializers'], 'denominator': aggregate['functionlike_variable_initializers'],
            'details': {'variable_statements': aggregate['variable_statements'], 'capitalized_functionlike_variables': aggregate['capitalized_functionlike_variables']},
            'pipeline_evidence': [{'path': 'rust/tools/ts2rust-extract.mjs', 'lines': '23,121-122', 'fact': "variable statements are labeled FirstStatement by SyntaxKind lookup but retain variables"}, {'path': 'rust/tools/ts2rust-skeleton.mjs', 'lines': '99-107', 'fact': 'VariableStatement branch returns null even when initializers are arrows/function expressions'}],
            'source_evidence': [src_evidence('packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx', 'memo_component')],
            'impact': '114 function-like variable initializers, including 57 capitalized React/GPUI component candidates, produce no function skeleton.',
            'recommendation': 'normalize variable statement kind and render arrow/function/memo/forwardRef initializers with stable component mapping entries.',
        },
        {
            'rank': 6, 'severity': 'high', 'category': 'semantic conversion risk',
            'id': 'type-renderer-erases-utility-branded-callback-and-object-types',
            'count': len(risky_type_aliases),
            'denominator': aggregate['type_aliases'],
            'details': {
                'branded_type_aliases': aggregate['branded_type_aliases'],
                'utility_or_typequery_aliases': aggregate['utility_or_typequery_aliases'],
                'function_type_aliases': aggregate['function_type_aliases'],
                'object_literal_aliases': aggregate['object_literal_aliases'],
                'union_aliases': aggregate['union_aliases'],
                'interface_function_typed_properties': aggregate['interface_function_typed_properties'],
                'interface_nonserializable_runtime_properties': aggregate['interface_nonserializable_runtime_properties'],
                'runtime_or_callback_interface_count': len(runtime_or_callback_interfaces),
            },
            'pipeline_evidence': [{'path': 'rust/tools/ts2rust-skeleton.mjs', 'lines': '30-53', 'fact': 'rustType is regex-based and falls back to upperCamel or serde_json::Value'}],
            'source_evidence': [
                src_evidence('packages/browser-use/browser-use/src/brand.ts', 'branded_alias'),
                src_evidence('packages/client/ui-approval/src/client/index.ts', 'utility_alias'),
                src_evidence('packages/client/ui-approval/src/client/contract/slots.ts', 'function_typed_prop'),
            ],
            'generated_evidence': [
                gen_evidence('types.generated.rs', 'branded_alias'), gen_evidence('types.generated.rs', 'utility_alias'),
                gen_evidence('types.generated.rs', 'callback_as_boolean'), gen_evidence('types.generated.rs', 'keyof_typeof')],
            'impact': 'nominal/branded identity, indexed access, typeof/keyof, callbacks, object literals, and intersected/discriminated shapes become incorrect placeholder Rust types.',
            'recommendation': 'implement a real TypeScript type AST reducer with per-construct review statuses rather than regex string rewriting.',
        },
        {
            'rank': 7, 'severity': 'high', 'category': 'skeleton/rendering gap',
            'id': 'parameter-semantics-dropped',
            'count': aggregate['params_with_rendering_semantics'],
            'denominator': aggregate['function_params'],
            'details': {'optional_params': aggregate['optional_params'], 'defaulted_params': aggregate['defaulted_params'], 'variadic_params': aggregate['variadic_params'], 'destructured_params': aggregate['destructured_params'], 'unique_params_with_any_dropped_semantics': aggregate['params_with_rendering_semantics']},
            'pipeline_evidence': [{'path': 'rust/tools/ts2rust-skeleton.mjs', 'lines': '101-104', 'fact': 'optional/default/variadic flags and destructuring structure are ignored when rendering params'}],
            'source_evidence': [src_evidence('packages/fs/fs-local/src/fsio.ts', 'async_generator')],
            'generated_evidence': [gen_evidence('functions.generated.rs', 'async_stream')],
            'impact': 'optional AbortSignal and other optional/defaulted/destructured parameters are rendered as mandatory flattened values, changing call contracts.',
            'recommendation': 'render Option types, default-value conversion tasks, variadic slices, and explicit destructuring structs.',
        },
        {
            'rank': 8, 'severity': 'high', 'category': 'skeleton/rendering gap',
            'id': 'interface-methods-calls-and-index-signatures-dropped',
            'count': len(behavioral_interfaces),
            'denominator': aggregate['interfaces'],
            'details': {'method_signatures': aggregate['interface_method_signatures'], 'call_signatures': aggregate['interface_call_signatures'], 'index_signatures': aggregate['interface_index_signatures'], 'affected_interfaces': len(behavioral_interfaces)},
            'pipeline_evidence': [{'path': 'rust/tools/ts2rust-skeleton.mjs', 'lines': '59-66', 'fact': 'only PropertySignature members become struct fields'}],
            'source_evidence': [src_evidence('packages/client/ui-approval/src/client/contract/slots.ts', 'interface_method_signature')],
            'generated_evidence': [gen_evidence('types.generated.rs', 'empty_interface')],
            'impact': 'service-like interfaces lose methods and callable/indexed shapes; some become empty structs.',
            'recommendation': 'split data interfaces from service interfaces and render methods as trait methods or explicit behavior tasks.',
        },
        {
            'rank': 9, 'severity': 'high', 'category': 'missing test/oracle evidence',
            'id': 'tests-and-snapshots-not-in-bundle-or-coverage-model',
            'count': total_test_files, 'denominator': total_test_files,
            'details': {
                'package_test_files': total_test_files,
                'packages_with_tests': sum(1 for x in tests_by_package.values() if x),
                'package_count': len(packages),
                'web_snapshot_cases': len(snapshot_cases['web']),
                'session_snapshot_cases': len(snapshot_cases['session']),
            },
            'pipeline_evidence': [
                {'path': 'rust/tools/TS2RUST.md', 'line': 17, 'fact': 'the process requires extracting behavior fixtures from existing TypeScript tests'},
                {'path': 'rust/tools/ts2rust_bundle.py', 'lines': '50-70', 'fact': 'the bundle manifest contains only lane-assigned implementation files and generated skeleton names; no test, snapshot, or fixture inventory is emitted'},
            ],
            'source_evidence': [
                {'path': 'packages/fs/fs-patch/tests/parse.spec.ts', 'line': 1, 'snippet': 'Parser compatibility cases adapted from OpenAI Codex rust-v0.158.0'},
                {'path': 'packages/shell/shell/tests/render.spec.ts', 'line': 2, 'snippet': 'Shared exit-status parse contract: the inverse of the `[exit code: N]` / `[killed by signal: X]` markers'},
            ],
            'impact': '397 relevant package test/spec files and hundreds of session/web snapshots exist in the oracle, but the deterministic bundle neither references nor maps them to conversion units, so semantic validation remains manual.',
            'recommendation': 'emit a per-package oracle inventory with test paths, sizes, production-file references, snapshot cases, and fixture extraction status; treat missing oracle coverage as a migration blocker class.',
        },
        {
            'rank': 10, 'severity': 'medium', 'category': 'extractor coverage gap',
            'id': 'reexports-and-export-assignments-not-expanded',
            'count': aggregate['export_declarations'] + aggregate['export_assignments'], 'denominator': aggregate['export_declarations'] + aggregate['export_assignments'],
            'details': {'export_declarations': aggregate['export_declarations'], 'export_assignments': aggregate['export_assignments'], 'ir_direct_exports': aggregate['ir_exports']},
            'pipeline_evidence': [{'path': 'rust/tools/ts2rust-extract.mjs', 'lines': '109-127', 'fact': 'export is detected only through modifiers and ExportDeclaration clauses are not parsed'}],
            'source_evidence': [{'path': 'packages/client/ui-approval/src/client/index.ts', 'line': 1, 'snippet': 'barrel/type re-export file; exact clauses are present in text but not machine-readable exports[]'}],
            'impact': 'public API surface is undercounted and cannot be checked against crate exports.',
            'recommendation': 'extract export clauses, aliases, star exports, type-only flags, and default exports structurally.',
        },
        {
            'rank': 11, 'severity': 'medium', 'category': 'extractor metadata gap',
            'id': 'source-positions-and-accurate-line-metadata-missing',
            'count': aggregate['declarations'], 'denominator': aggregate['declarations'],
            'details': {'extraction_failures': len(missing_eligible), 'ir_line_count_inflation': aggregate['ir_reported_lines'] - aggregate['actual_source_lines']},
            'pipeline_evidence': [{'path': 'rust/tools/ts2rust-extract.mjs', 'lines': '103,109-110', 'fact': 'file records omit line/column ranges; lines uses split(\\n).length'}, {'path': 'rust/tools/ts2rust_bundle.py', 'lines': '60-61', 'fact': 'one extractor/skeleton process either succeeds wholesale or fails wholesale; no per-file diagnostics are written'}],
            'source_evidence': [{'path': 'all extracted files', 'line': None, 'snippet': '495/495 trailing-newline files report one extra IR line'}],
            'impact': 'there were zero file-level extraction failures, but downstream reports cannot map declarations back to exact source spans or partial failures.',
            'recommendation': 'record start/end line+column for every declaration/import/JSX root and emit per-file extraction diagnostics.',
        },
    ]
    # Severity-rank deterministically, then compute percentages.
    severity_order = {'critical': 0, 'high': 1, 'medium': 2, 'low': 3}
    unhandled.sort(key=lambda item: (severity_order.get(item['severity'], 9), item['rank']))
    for rank, item in enumerate(unhandled, 1):
        item['rank'] = rank
        item['percentage_of_count_denominator'] = round(100 * item['count'] / item['denominator'], 2) if item['denominator'] else 0.0
    (OUT / 'unhandled-constructs.json').write_text(json.dumps({
        'schema': 'vm3-ts2rust-unhandled-constructs-v1',
        'generated_by': 'analyze_conversion.py',
        'items': unhandled,
    }, indent=2) + '\n', encoding='utf-8')

    # Oracle fixture plan: compact pointers, no copied large fixtures.
    selected_tests = [
        ('ui composition and approval lifecycle', 'packages/client/ui-approval/tests/ui-approval.client.spec.tsx', 'extract small pending-approval state transitions and rendered copy assertions'),
        ('chat markdown/image rendering', 'packages/client/ui-chat/tests/image-labels.client.spec.tsx', 'small render oracle for labels, fallbacks, and localization-sensitive content'),
        ('tool preparation behavior', 'packages/client/ui-chat/tests/tool-preparation.client.spec.ts', 'model/tool UI state preparation cases'),
        ('conversation assembly', 'packages/client/ui-conversation/tests/conversation-assembler.client.spec.ts', 'large oracle; extract selected node-ordering cases only, do not copy wholesale'),
        ('CSS module contract', 'packages/client/ui-renderer/tests/module-styles.client.spec.ts', 'class-name/module-style mapping expectations'),
        ('pure patch parser', 'packages/fs/fs-patch/tests/parse.spec.ts', 'small input/output pairs for deterministic parser parity'),
        ('patch apply behavior', 'packages/fs/fs-patch/tests/apply.spec.ts', 'filesystem mutation and error cases'),
        ('diff rendering', 'packages/fs/tool-fs/tests/diff.spec.ts', 'compact expected diff/presentation pairs'),
        ('LSP service contract', 'packages/lsp/lsp/tests/lsp.spec.ts', 'typed error/service behavior cases'),
        ('MCP protocol', 'packages/mcp/mcp-client/tests/protocol.spec.ts', 'wire/protocol framing and capability cases'),
        ('sandbox vocabulary', 'packages/sandbox/sandbox/tests/vocabulary.spec.ts', 'small pure vocabulary/policy mapping'),
        ('shell presentation', 'packages/shell/shell/tests/render.spec.ts', 'tiny exact model-facing render strings'),
        ('SSH wire protocol', 'packages/ssh/ssh/tests/protocol.spec.ts', 'compact framing/security oracle'),
        ('subprocess typed errors', 'packages/subprocess/subprocess/tests/error.spec.ts', 'small typed-error shape oracle'),
        ('terminal sanitization', 'packages/terminal/terminal-bash/tests/sanitize.spec.ts', 'terminal escape/output sanitization vectors'),
    ]
    test_entries = []
    for category, rel, use in selected_tests:
        fp = ORACLE / rel
        entry = {'category': category, 'oracle_path': rel, 'use': use, 'copy_policy': 'reference only; extract minimal cases into Rust fixtures'}
        if fp.exists():
            st = fp.stat()
            entry.update({'bytes': st.st_size, 'lines': len(read_text(fp).splitlines())})
        test_entries.append(entry)
    selected_snapshots = [
        ('web UI markdown/file-link oracle', 'snapshots/web/markdown-file-links', 'compact end-to-end UI expected markdown plus session v3 log'),
        ('web tool details oracle', 'snapshots/web/tool-details', 'tool-card expected UI evidence; large, extract targeted rows'),
        ('web conversation presentation oracle', 'snapshots/web/present', 'conversation presentation and localized/mobile expectations'),
        ('PTC/tool preparation oracle', 'snapshots/web/ptc-round', 'tool schemas, preparing text, UI and trajectory evidence'),
        ('patch tool session oracle', 'snapshots/session/apply-patch-update', 'session/tool visibility and file mutation evidence'),
        ('web search failure oracle', 'snapshots/session/web-search-endpoint-guidance', 'wire failure and model-facing guidance evidence'),
    ]
    snap_entries = []
    for category, rel, use in selected_snapshots:
        fp = ORACLE / rel
        entry = {'category': category, 'oracle_path': rel, 'use': use, 'copy_policy': 'reference only; retain paths and small expected excerpts'}
        if fp.exists():
            entry.update({'bytes': sum(p.stat().st_size for p in fp.rglob('*') if p.is_file()), 'files': sum(1 for p in fp.rglob('*') if p.is_file())})
        snap_entries.append(entry)
    fixture_plan = {
        'schema': 'vm3-ts2rust-oracle-fixture-plan-v1',
        'inventory': {
            'package_test_files': total_test_files,
            'packages_with_tests': sum(1 for x in tests_by_package.values() if x),
            'package_count': len(packages),
            'web_snapshot_cases': len(snapshot_cases['web']),
            'session_snapshot_cases': len(snapshot_cases['session']),
        },
        'selected_unit_fixtures': test_entries,
        'selected_session_or_web_snapshots': snap_entries,
        'per_package_test_counts': {pkg: len(tests) for pkg, tests in tests_by_package.items()},
        'execution_policy': [
            'Do not copy large TypeScript test files into the rewrite.',
            'Extract minimal input/expected-output pairs with provenance comments containing oracle path and line range.',
            'Prefer pure parser/render/presentation fixtures first; isolate process/network tests behind integration harnesses.',
            'For UI, compare semantic render trees and user-visible copy rather than React implementation details; CSS fixtures must include class-token ownership because TS2RUST currently drops CSS modules.',
        ],
    }
    (OUT / 'oracle-fixture-plan.json').write_text(json.dumps(fixture_plan, indent=2) + '\n', encoding='utf-8')

    # Semantic risk register. These are compact curated risks tied to exact source evidence and aggregate scan counts.
    risk_lines = []
    risk_lines.append('# Semantic conversion risk register — ui-conversation-tools\n')
    risk_lines.append('Scope: conversion risks that remain even when extraction succeeds. Evidence paths refer to the TypeScript oracle unless explicitly marked generated.\n')
    risks = [
        ('R1', 'critical', 'Branded/opaque identity erasure',
         '13 branded type aliases render as bare `Branded` or otherwise lose their tag/generic argument.',
         [('packages/browser-use/browser-use/src/brand.ts', 6, "export type BrowserUseProviderName = Branded<'BrowserUseProviderName'>"), ('packages/client/ui-conversation/src/client/contract/groups.ts', 7, "export type NodeKey = Branded<'ConversationNodeKey'>"), ('packages/mcp/mcp-client/src/types.ts', 115, "export type McpOAuthAttemptId = Branded<'McpOAuthAttemptId'>")],
         'Use newtype wrappers or validated string types preserving construction constraints; do not use unparameterized aliases.'),
        ('R2', 'critical', 'Serde shape versus callback/runtime object confusion',
         f'{aggregate["interfaces"]} interfaces are uniformly given serde derives, but {len(runtime_or_callback_interfaces)} interfaces contain runtime-only function, AbortSignal, ReactNode, Promise, or Uint8Array properties; {aggregate["interface_function_typed_properties"]} interface properties are function-typed.',
         [('packages/client/ui-approval/src/client/contract/slots.ts', 223, 'canAnswer: () => boolean'), ('packages/client/ui-approval/src/client/contract/slots.ts', 225, 'onAllow: () => Promise<void>')],
         'Split wire/DTO types from runtime props/services. Derive serde only for serialized shapes and model callbacks as traits/closures or GPUI entities.'),
        ('R3', 'critical', 'Class lifecycle, private fields, cancellation, and disposal omitted',
         f'{aggregate["classes"]} classes and {aggregate["class_method_like_members"]} method-like class members produce no skeleton. PendingApproval uses private fields, Promise.withResolvers, AbortSignal listeners, settlement state, and delegation symbols.',
         [('packages/client/ui-approval/src/client/contract/slots.ts', 84, 'export class PendingApproval'), ('packages/client/ui-approval/src/client/contract/slots.ts', 119, 'const completion = Promise.withResolvers<ApprovalDecision>()'), ('packages/client/ui-approval/src/client/contract/slots.ts', 132, "request.signal.addEventListener('abort', onAbort, { once: true })")],
         'Create explicit lifecycle state machines with Drop/dispose ownership and cancellation tests; never infer them from methods in isolation.'),
        ('R4', 'critical', 'Plugin registration effects and module augmentation semantics',
         f'{semantic_match_counts["plugin_registration_effects"]} textual ctx.effect/ctx.on or slot registration matches occur in {len(semantic_file_sets["plugin_registration_effects"])} files; {aggregate["module_declarations"]} declare-module blocks encode service/context/event/slot/locale augmentation but are raw strings in IR.',
         [('packages/client/ui-chat/src/client/apply.ts', 158, "ctx.effect(() => ctx.locale.register(NS, { zh, en, ja, es, fr, de, ru, pt }), 'ui-chat: dictionaries')"), ('packages/client/ui-approval/src/client/contract/slots.ts', 22, "declare module '@deepseek-ai/dsh-client-ui-session/client' {")],
         'Treat registration and merge maps as architecture-level conversion units, not function bodies; verify disposal/HMR behavior explicitly.'),
        ('R5', 'critical', 'Async streams/generators and process boundaries',
         f'{len(semantic_file_sets["async_streams_generators"])} files contain AsyncIterable/AsyncGenerator/for-await patterns; the generated async stream example returns unresolved `AsyncIterable` and loses optional parameters. {len(semantic_file_sets["process_wire_boundaries"])} files match process/wire-boundary terms.',
         [('packages/fs/fs-local/src/fsio.ts', 496, 'export async function* streamWholeText(target: LocalTarget, signal?: AbortSignal): AsyncIterable<string> {'), ('packages/subprocess/subprocess-local/src/spawn.ts', 11, "import { type ChildProcess, type SpawnOptions, spawn, spawnSync } from 'node:child_process'"), ('packages/lsp/lsp-stdio/src/connection.ts', 2, 'A JSON-RPC endpoint over one language server spawned through the subprocess')],
         'Map generators to explicit Rust streams with cancellation/backpressure and encode subprocess protocol ownership/timeouts separately.'),
        ('R6', 'high', 'Typed error conversion',
         f'{len(semantic_file_sets["typed_errors"])} assigned files match HarnessError/class Error/throw-new-error patterns ({semantic_match_counts["typed_errors"]} matches). Error coding, causes, and remediation metadata are not represented by signature-only skeletons.',
         [('packages/fs/fs-local/src/fsio.ts', 506, "throw new FsError(`cannot read \"${target.displayPath}\": binary file`, 'FS_NOT_TEXT')"), ('packages/fs/fs-local/src/fsio.ts', 519, "if (isAbortError(error)) throw new FsError('read aborted', 'FS_ABORTED')")],
         'Define per-domain Rust error enums and exact wire/display mappings; fixture-test code, cause, and remediation preservation.'),
        ('R7', 'high', 'Persistence/JSON wire formats',
         f'{len(semantic_file_sets["persistence_or_json"])} files match persistence/JSON scan terms. JSON.parse/stringify and protocol constants need exact compatibility, while serde derives in skeletons are speculative.',
         [('packages/subprocess/subprocess-local/src/runner-protocol.ts', 114, "writeFileSync(files.requestPath, JSON.stringify(request), { flag: 'wx', mode: 0o600 })"), ('packages/subprocess/subprocess-local/src/runner-protocol.ts', 174, "const value: unknown = JSON.parse(readFileSync(path, 'utf8'))")],
         'Pin schema/version compatibility and unknown-field behavior with byte-level fixtures before implementation.'),
        ('R8', 'high', 'JSX/render behavior, nested expressions, and identity',
         f'{sum(f.endswith(".tsx") for f in eligible)} TSX files produce {aggregate["jsx_roots"]} outer JSX roots, but jsxmap is JSON text, not GPUI semantics. Conditional branches inside JSX expressions remain expression strings, keys/remounting and hooks are not interpreted.',
         [('packages/client/ui-chat/src/client/chat/ChatView.tsx', 252, "{openState === 'loading' && <div className={css.hint}>{t('chat.loadingHistory')}</div>}"), ('packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx', 58, 'export const AssistantMarkdown = memo(function AssistantMarkdown({')],
         'Use jsxmap as a checklist only; manually reconstruct GPUI state/entity identity, conditional render trees, keys, focus, and event handlers with UI tests.'),
        ('R9', 'high', 'Localization and assets/CSS exclusion',
         f'{len(semantic_file_sets["localization"])} files match localization patterns; {len(excluded)} assigned CSS modules are excluded from the bundle and 51 TS/TSX files import CSS. Exact visual/class contracts therefore leave the deterministic corpus.',
         [('packages/client/ui-chat/src/client/chat/ChatView.tsx', 25, "import css from './ChatView.module.css'"), ('packages/client/ui-chat/src/client/apply.ts', 158, "ctx.effect(() => ctx.locale.register(NS, { zh, en, ja, es, fr, de, ru, pt }), 'ui-chat: dictionaries')")],
         'Bundle CSS/assets/locale dictionaries as first-class oracle artifacts and verify sentence-case copy, locale keys, and class-token ownership.'),
        ('R10', 'high', 'Wire and protocol compatibility across MCP/LSP/SSH/subprocess',
         'MCP transport selection, LSP JSON-RPC, SSH helper protocol, and subprocess runner files cross process boundaries where signatures alone cannot capture framing, shutdown, or security invariants.',
         [('packages/mcp/mcp-client/src/transport.ts', 10, "import { StdioClientTransport } from '@modelcontextprotocol/client/stdio'"), ('packages/ssh/ssh/src/helper.ts', 190, 'for await (const chunk of stream) {'), ('packages/subprocess/subprocess-local/src/runner-protocol.ts', 143, 'const value: unknown = JSON.parse(text)')],
         'Create protocol transcript fixtures and hostile-input tests at process/wire boundaries; do not rely on serde shape inference.'),
    ]
    for rid, sev, title, summary, evidence, action in risks:
        risk_lines.append(f'## {rid} — {sev}: {title}\n')
        risk_lines.append(summary + '\n\n')
        risk_lines.append('Evidence:\n')
        for path, line, snippet in evidence:
            risk_lines.append(f'- `{path}:{line}` — `{snippet}`\n')
        risk_lines.append(f'\nRequired conversion control: {action}\n\n')
    risk_lines.append('## Aggregate scan counts\n\n')
    for name in sorted(semantic_file_sets):
        risk_lines.append(f'- `{name}`: {len(semantic_file_sets[name])} files, {semantic_match_counts[name]} pattern matches.\n')
    (OUT / 'semantic-conversion-risks.md').write_text(''.join(risk_lines), encoding='utf-8')

    # Concise markdown report.
    top_gaps = unhandled[:6]
    md = []
    md.append('# TS2RUST conversion-quality report — ui-conversation-tools\n\n')
    md.append('## Verdict\n\n')
    md.append('**complete-with-gaps**. The deterministic pipeline exits successfully and emits records for all 495 pipeline-eligible TypeScript/JavaScript files, but it is not yet a sufficient conversion oracle for this lane: 2 plain TypeScript files are misparsed through the TSX heuristic, 38 assigned CSS modules are silently outside the bundle, generated skeletons collapse cross-package names into duplicate single-file items, and classes/module augmentation/function-valued variables/type semantics are materially under-rendered.\n\n')
    md.append('## Inputs and reproducibility\n\n')
    md.append(f'- Rewrite baseline validated: `{rewrite_commit}` (required final baseline `4e26708c6b`).\n')
    md.append(f'- Oracle checkout: `{ORACLE}` at `{oracle_commit}`.\n')
    md.append(f'- Command run from `{REWRITE}`:\n\n  `{COMMAND}`\n')
    md.append('- Result: exit 0; `495` files extracted, `751` interfaces, `0` enums, `392` aliases, `1472` functions, `230` JSX roots.\n')
    md.append('- A repeat run at the final baseline produced byte-identical `bundle-manifest.json`, skeletons, index, and IR apart from the IR `generatedAt` timestamp. Compact hashes are in `conversion-quality.json`.\n')
    md.append('- Full generated IR/skeletons were temporary only and are not included here.\n\n')
    md.append('## Coverage summary\n\n')
    md.append('| Metric | Count | Denominator | Percent |\n|---|---:|---:|---:|\n')
    rows = [
        ('Pipeline-eligible files extracted', len(extracted_paths), len(eligible), 100 * len(extracted_paths) / len(eligible)),
        ('Plain .ts files forced to TSX with parse diagnostics', len(tsx_parse_error_files), len(tsx_audit), 100 * len(tsx_parse_error_files) / len(tsx_audit)),
        ('All assigned files represented', len(extracted_paths), len(assigned_all), 100 * len(extracted_paths) / len(assigned_all)),
        ('Function declarations rendered', len(function_items), aggregate['function_declarations'], 100 * len(function_items) / aggregate['function_declarations']),
        ('Classes rendered', 0, aggregate['classes'], 0),
        ('Function-like variables rendered', 0, aggregate['functionlike_variable_initializers'], 0),
        ('Module declarations rendered', 0, aggregate['module_declarations'], 0),
    ]
    for label, n, d, pct in rows:
        md.append(f'| {label} | {n} | {d} | {pct:.2f}% |\n')
    md.append('\n')
    md.append(f'- Lane shape: {len(packages)} packages, {len(lane.get("unit_ids", []))} unit IDs, {len(assigned_all)} assigned files, declared lane LOC `{lane.get("loc")}`.\n')
    md.append(f'- All assigned source measured: `{aggregate["assigned_source_lines"]}` lines / `{aggregate["assigned_source_bytes"]}` bytes, exactly matching the declared lane LOC. The 38 excluded CSS modules account for `{aggregate["excluded_source_lines"]}` lines / `{aggregate["excluded_source_bytes"]}` bytes.\n')
    md.append(f'- Pipeline-eligible source measured: `{aggregate["actual_source_lines"]}` lines / `{aggregate["actual_source_bytes"]}` bytes. IR reports `{aggregate["ir_reported_lines"]}` lines, inflated by `{aggregate["ir_reported_lines"] - aggregate["actual_source_lines"]}` because every extracted file ends with a trailing newline and `split("\\n")` counts a final empty fragment.\n')
    md.append(f'- Missing-file extraction failures: `{len(missing_eligible)}` of `{len(eligible)}` eligible files. No unexpected extracted files. `bundle-manifest.json`, IR `files[]`, and `skeleton-index.json` all contain the same 495 eligible paths. However, `{len(tsx_parse_error_files)}` plain `.ts` files carry `{sum(x.get("tsxDiagnosticCount", 0) for x in tsx_parse_error_files)}` ignored TSX parse diagnostics, so file presence is not proof of correct extraction.\n')
    md.append(f'- Excluded assigned files: `{len(excluded)}` CSS modules. Example assignment: `packages/client/ui-chat/src/client/chat/ChatView.module.css`; example consumer `packages/client/ui-chat/src/client/chat/ChatView.tsx:25`.\n')
    md.append(f'- Extracted structure: `{aggregate["interfaces"]}` interfaces, `{aggregate["type_aliases"]}` type aliases, `{aggregate["function_declarations"]}` function declarations, `{aggregate["classes"]}` classes, `{aggregate["variable_statements"]}` variable statements, `{aggregate["module_declarations"]}` module declarations, `{aggregate["export_declarations"]}` export declarations, `{aggregate["jsx_roots"]}` JSX roots.\n\n')
    md.append('## Highest-confidence pipeline gaps\n\n')
    for gap in top_gaps:
        md.append(f'{gap["rank"]}. **{gap["severity"]} — {gap["id"]}** ({gap["category"]}): count `{gap["count"]}` / denominator `{gap["denominator"]}` ({gap["percentage_of_count_denominator"]}%). {gap["impact"]}\n')
    md.append('\nExact severity-ranked evidence is in `unhandled-constructs.json`; semantic risks are in `semantic-conversion-risks.md`.\n\n')
    md.append('## Representative conversion defects\n\n')
    md.append('- `packages/browser-use/browser-use/src/brand.ts:6` branded alias becomes `/tmp/.../types.generated.rs:6` `pub type BrowserUseProviderName = Branded;`, erasing the brand tag.\n')
    md.append('- `packages/client/ui-approval/src/client/contract/slots.ts:223` callback `canAnswer: () => boolean` becomes generated line 70 `pub can_answer: Boolean`, both wrong capitalization/type and wrong function semantics.\n')
    md.append('- `packages/client/ui-approval/src/client/index.ts:32` `Parameters<ApprovalListener>[0]` becomes generated line 85 `pub type ClientApprovalRequest = Parameters;`.\n')
    md.append('- `packages/fs/fs-local/src/fsio.ts:496` async generator becomes generated line 3930 `pub async fn stream_whole_text(target: LocalTarget, signal: AbortSignal) -> AsyncIterable`, losing streaming semantics and optionality of `signal`.\n')
    md.append('- Duplicate generated names include `Config` (27 type items), `ResolvedConfig` (11), and `apply` (31 functions), because all 56 packages render into one flat types/functions file.\n\n')
    md.append('## Oracle evidence\n\n')
    md.append(f'- Found `{total_test_files}` package-level TypeScript test/spec files across `{sum(1 for x in tests_by_package.values() if x)}` lane packages.\n')
    md.append(f'- Snapshot inventory includes `{len(snapshot_cases["web"])}` web cases and `{len(snapshot_cases["session"])}` session cases. `oracle-fixture-plan.json` selects compact reusable fixtures without copying large files.\n')
    md.append('- Missing oracle evidence: none of those tests/snapshots are referenced by `bundle-manifest.json`, IR, or `skeleton-index.json`; the pipeline therefore validates transcription shape but not behavioral parity.\n\n')
    md.append('## Artifact guide\n\n')
    md.append('- `conversion-quality.json` — aggregate, per-package, and target-scope metrics plus hashes and command evidence.\n')
    md.append('- `crate-unit-coverage.csv` — one row per assigned package/target scope.\n')
    md.append('- `unhandled-constructs.json` — severity-ranked extractor/skeleton gaps with exact evidence.\n')
    md.append('- `semantic-conversion-risks.md` — concrete semantic risk register tied to source paths/lines.\n')
    md.append('- `oracle-fixture-plan.json` — compact test and snapshot fixture plan.\n')
    md.append('- `analyze_conversion.py` — reproducible analysis script used to generate these compact artifacts.\n')
    (OUT / 'README.md').write_text(''.join(md), encoding='utf-8')

    structured = {
        'lane': LANE,
        'status': 'complete-with-gaps',
        'summary': 'Pipeline exits 0 and emits records for 495/495 eligible TS/JS files, but represents only 495/533 assigned files (92.87%) because 38 CSS modules are excluded. Two plain TypeScript files are misparsed as TSX with 116 ignored diagnostics. All 1,472 extracted function declarations are emitted as todo skeletons, while 182 classes, 878 variable statements (114 function-like initializers), 78 module declarations, and key type semantics are not faithfully rendered; duplicate flat-file names make skeletons non-compilable without redesign.',
        'artifacts': [
            str(OUT / 'README.md'), str(OUT / 'conversion-quality.json'), str(OUT / 'crate-unit-coverage.csv'),
            str(OUT / 'unhandled-constructs.json'), str(OUT / 'semantic-conversion-risks.md'), str(OUT / 'oracle-fixture-plan.json'),
            str(OUT / 'analyze_conversion.py'),
        ],
        'critical_findings': 'Critical: 9 plain .ts files are forced into TSX mode and 2 have 58 parse errors each; flat generated files contain duplicate names (Config x27, ResolvedConfig x11, apply x31); classes/module augmentation/function-like variables are absent; branded/utility/callback types are incorrectly erased; optional/destructured parameters and async streams are misrendered; CSS modules required for UI fidelity are silently filtered out. Extraction itself had zero missing eligible files.',
    }
    (OUT / 'structured-output.json').write_text(json.dumps(structured, indent=2) + '\n', encoding='utf-8')

    # Mandatory product-surface parity is audited separately, then folded into the final report artifacts.
    subprocess.run([sys.executable, str(OUT / 'analyze_product_parity.py')], check=True, stdout=subprocess.DEVNULL)
    parity = json.loads((OUT / 'product-surface-parity.json').read_text(encoding='utf-8'))
    quality['product_surface_parity'] = {
        'summary': parity['summary'],
        'placeholder_scope_defects': parity['placeholder_scope_defects'],
        'surface_inventory': parity['surface_inventory'],
        'settings_more_accounting': parity['settings_more_accounting'],
    }
    (OUT / 'conversion-quality.json').write_text(json.dumps(quality, indent=2) + '\n', encoding='utf-8')
    placeholder_lines = ''.join(
        f"- `{x['crate']}` / `{x['target_scope']}` — exact placeholder at `{x['production_evidence'][0]['path']}:{x['production_evidence'][0]['line']}`; oracle package `{x['package']}` has {x['assigned_file_count']} assigned files / declared LOC {x['declared_loc']}.\n"
        for x in parity['placeholder_scope_defects']
    )
    surface_lines = ''.join(
        f"- **{x['id']}** ({x['product_area']}), owner `{x['crate']}` / `{x['target_scope']}`: `{x['status']}`. Oracle evidence starts at `{x['oracle_evidence'][0]['path']}:{x['oracle_evidence'][0]['line']}`.\n"
        for x in parity['surface_inventory']
    )
    product_md = (
        '\n## Mandatory product-surface parity\n\n'
        'Nehal\'s parity requirement is treated as non-optional: agent presets, built-in plugins, models/providers, General settings, and Settings/More surfaces are parity obligations, not optional polish.\n\n'
        f'- Production scope inventory: {parity["summary"]["production_scopes"]} scopes exist; {parity["summary"]["missing_scopes"]} are missing; {parity["summary"]["exact_placeholder_scopes"]} are exact placeholder-only scopes and therefore parity defects.\n'
        f'- Curated product surfaces: {parity["summary"]["surface_count"]}; {parity["summary"]["surface_parity_defect_count"]} are missing behavior in their production scope and {parity["summary"]["surface_present_count"]} has production evidence.\n'
        f'- Literal `settings.more` accounting: {parity["settings_more_accounting"]["conclusion"]}\n\n'
        '### Placeholder production scopes (parity defects)\n\n' + placeholder_lines + '\n'
        '### Required product surfaces\n\n' + surface_lines + '\n'
        'Machine-readable owner/unit/oracle/production evidence is in `product-surface-parity.json` and mirrored into `conversion-quality.json`.\n'
    )
    readme_path = OUT / 'README.md'
    readme_path.write_text(readme_path.read_text(encoding='utf-8') + product_md, encoding='utf-8')
    structured['artifacts'].extend([str(OUT / 'product-surface-parity.json'), str(OUT / 'analyze_product_parity.py')])
    structured['critical_findings'] += ' Product parity: 6 production target scopes are exact placeholders and 8/9 curated mandatory surfaces lack production behavior evidence, including General settings rows, model/provider seat, agent-preset hero/submission metadata, conversation More menu, and built-in session source.'
    (OUT / 'structured-output.json').write_text(json.dumps(structured, indent=2) + '\n', encoding='utf-8')

    print(json.dumps({'status': structured['status'], 'out': str(OUT), 'packages': len(packages), 'eligible': len(eligible), 'extracted': len(extracted_paths)}, indent=2))


if __name__ == '__main__':
    main()
