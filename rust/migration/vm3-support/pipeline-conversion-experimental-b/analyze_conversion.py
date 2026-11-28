#!/usr/bin/env python3
"""Objective conversion-quality analyzer for lane experimental-b.

Reads the generated /tmp ts2rust bundle and oracle sources, then writes the required
compact machine-readable and Markdown artifacts beside this script. This is validation
 tooling only; it does not mutate either repository.
"""
from __future__ import annotations

import csv
import json
import os
import posixpath
import re
import subprocess
from collections import Counter, defaultdict
from datetime import datetime, timezone
from pathlib import Path

ARTIFACT_DIR = Path(__file__).resolve().parent
REWRITE = Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
TMP = Path('/tmp/ts2rust-validation-experimental-b')
LANE = 'experimental-b'
COMMAND = "python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane experimental-b --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-experimental-b"

CODE_EXTS = ('.ts', '.tsx', '.js', '.mjs')
SKIP_DIRS = {'node_modules', 'lib', 'dist', '.git'}


def read_json(path: Path):
    return json.loads(path.read_text(encoding='utf-8'))


def pct(num: float, den: float) -> float:
    return round((num / den) * 100, 2) if den else 100.0


def physical_lines(path: Path) -> int:
    return len(path.read_text(encoding='utf-8').splitlines())


def git_head(repo: Path) -> str:
    try:
        return subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=repo, text=True).strip()
    except Exception:
        return 'unknown'


def scan_package_files(package: str):
    base = ORACLE / package
    src_code = []
    tests = []
    fixtures = []
    support = []
    assets = []
    locales = []
    if not base.exists():
        return src_code, tests, fixtures, support, assets, locales
    for dirpath, dirnames, filenames in os.walk(base):
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
        for filename in filenames:
            absolute = Path(dirpath) / filename
            rel = absolute.relative_to(ORACLE).as_posix()
            lower = filename.lower()
            in_src = f'{package}/src/' in rel
            in_test_tree = '/tests/' in rel or '/test/' in rel
            if in_src and lower.endswith(CODE_EXTS):
                src_code.append(rel)
            if lower.endswith(('.ts', '.tsx', '.js', '.mjs')):
                if 'fixture' in rel.lower() and in_test_tree:
                    fixtures.append(rel)
                elif re.search(r'\.(spec|test|e2e)\.(ts|tsx|js|mjs)$', lower):
                    tests.append(rel)
                elif in_test_tree:
                    support.append(rel)
            if lower.endswith(('.css', '.svg', '.png', '.jpg', '.jpeg', '.gif', '.webp', '.woff', '.woff2')):
                assets.append(rel)
            if '/locale/' in rel and lower.endswith('.json'):
                locales.append(rel)
    return sorted(src_code), sorted(tests), sorted(fixtures), sorted(support), sorted(assets), sorted(locales)


def resolve_relative(root: Path, source: str, spec: str):
    base = posixpath.normpath(posixpath.join(posixpath.dirname(source), spec))
    candidates = []
    if posixpath.splitext(base)[1]:
        candidates.append(base)
    else:
        for ext in ('', '.ts', '.tsx', '.js', '.mjs', '.css', '.json'):
            candidates.append(base + ext)
        for ext in ('.ts', '.tsx', '.js', '.mjs', '.css', '.json'):
            candidates.append(base + '/index' + ext)
    for candidate in candidates:
        if (root / candidate).is_file():
            return candidate, True
    return (candidates[0] if candidates else base), False


def line_snippet(path: str, needle: str | re.Pattern, max_len=180):
    try:
        lines = (ORACLE / path).read_text(encoding='utf-8').splitlines()
    except Exception:
        return None
    rx = re.compile(needle) if isinstance(needle, str) else needle
    for index, line in enumerate(lines, 1):
        if rx.search(line):
            return {'path': path, 'line': index, 'snippet': line.strip()[:max_len]}
    return None


def scan_semantic_patterns(files):
    patterns = {
        'branded_or_opaque_types': r'Branded<|unique symbol|__brand|\bbrandString\b',
        'async_streams_generators': r'async function\*|function\*|AsyncIterable|AsyncGenerator|for await|ReadableStream|TransformStream',
        'class_lifecycle_disposal': r'\bdispose\s*\(|Disposable|ctx\.effect|ctx\.on\(|AbortController',
        'plugin_registration_effects': r'ctx\.effect|ctx\.on\(|\.register\(|export\s+(async\s+)?function\s+apply|export\s+const\s+apply',
        'error_typing': r'HarnessError|throw new|catch\s*\(|instanceof Error|errorCode',
        'event_maps_module_augmentation': r'interface\s+\w*EventMap|declare\s+module|EventMap\b',
        'persistence_formats': r'SCHEMA_VERSION|FORMAT_VERSION|schemaVersion|validateSessionLog|serialize|deserialize',
        'localization_assets': r'\.module\.css|locale/|locales|\bt\(|\.svg|\.png',
        'process_wire_boundaries': r'child_process|worker_threads|new Worker|postMessage|WebSocket|EventSource|fetch\(|jsonrpc|JSON-RPC|spawn\(',
        'zod_runtime_schemas': r'\bz\.object\(',
    }
    result = {}
    for name, pattern in patterns.items():
        rx = re.compile(pattern)
        matches = 0
        file_count = 0
        examples = []
        for path in files:
            try:
                lines = (ORACLE / path).read_text(encoding='utf-8').splitlines()
            except Exception:
                continue
            file_matches = []
            for line_no, line in enumerate(lines, 1):
                found = rx.findall(line)
                if found:
                    file_matches.append((line_no, line.strip(), len(found)))
            if file_matches:
                file_count += 1
                matches += sum(x[2] for x in file_matches)
                for line_no, snippet, _ in file_matches[:2]:
                    if len(examples) < 8:
                        examples.append({'path': path, 'line': line_no, 'snippet': snippet[:180]})
        result[name] = {'files': file_count, 'matches': matches, 'examples': examples, 'pattern': patterns[name]}
    return result


def rust_type(ts_type):
    """Python mirror of rust/tools/ts2rust-skeleton.mjs rustType for measurement only."""
    if not ts_type:
        return 'serde_json::Value'
    t = re.sub(r'\s+', ' ', ts_type.strip())
    optional = bool(re.search(r'(^|\| )\s*(undefined|null)\s*($|\|)', t))
    t = ' | '.join(x.strip() for x in t.split('|') if x.strip() not in ('undefined', 'null'))
    def upper_camel(value):
        parts = [x for x in re.split(r'[^A-Za-z0-9]+', value) if x]
        return ''.join(x[0].upper() + x[1:] for x in parts) or 'Value'
    if re.fullmatch(r'string|String', t):
        base = 'String'
    elif re.fullmatch(r'number|integer|float|double', t):
        base = 'f64'
    elif re.fullmatch(r'boolean', t):
        base = 'bool'
    elif re.fullmatch(r'void|undefined|null', t):
        base = '()'
    elif re.fullmatch(r'unknown|any|object', t):
        base = 'serde_json::Value'
    elif re.match(r'^readonly\s+', t):
        base = rust_type(re.sub(r'^readonly\s+', '', t))
    else:
        m = re.fullmatch(r'Array<(.+)>', t)
        if m:
            base = f'Vec<{rust_type(m.group(1))}>'
        else:
            m = re.fullmatch(r'(.+)\[\]', t)
            if m:
                base = f'Vec<{rust_type(m.group(1))}>'
            else:
                m = re.fullmatch(r'Record<\s*string\s*,\s*(.+)>', t)
                if m:
                    base = f'std::collections::HashMap<String, {rust_type(m.group(1))}>'
                else:
                    m = re.fullmatch(r'Map<\s*([^,]+)\s*,\s*(.+)>', t)
                    if m:
                        base = f'std::collections::HashMap<{rust_type(m.group(1))}, {rust_type(m.group(2))}>'
                    else:
                        m = re.fullmatch(r'Set<(.+)>', t)
                        if m:
                            base = f'std::collections::HashSet<{rust_type(m.group(1))}>'
                        else:
                            m = re.fullmatch(r'Promise<(.+)>', t)
                            if m:
                                base = rust_type(m.group(1))
                            elif re.fullmatch(r"'[^']*'(\s*\|\s*'[^']*')*", t) or re.fullmatch(r'"[^"]*"(\s*\|\s*"[^"]*")*', t):
                                base = 'String'
                            elif t.startswith('{'):
                                base = 'serde_json::Value'
                            else:
                                base = upper_camel(re.sub(r'<.*$', '', t))
    return f'Option<{base}>' if optional and base != '()' else base


def literal_union_values(type_text):
    if not type_text:
        return None
    parts = [x.strip() for x in type_text.split('|')]
    if len(parts) < 2:
        return None
    values = []
    for part in parts:
        m = re.fullmatch(r"['\"](.*)['\"]", part)
        if not m:
            return None
        values.append(m.group(1))
    return values


def main():
    lanes = read_json(REWRITE / 'rust/migration/lanes.json')
    lane = next(x for x in lanes['lanes'] if x.get('lane') == LANE)
    manifest = read_json(TMP / 'bundle-manifest.json')
    ir = read_json(TMP / 'ts2rust-ir.json')
    index = read_json(TMP / 'skeleton-index.json')
    probe = read_json(TMP / 'ast-probe.json')
    types_text = (TMP / 'types.generated.rs').read_text(encoding='utf-8')
    functions_text = (TMP / 'functions.generated.rs').read_text(encoding='utf-8')
    components_text = (TMP / 'components.generated.jsxmap').read_text(encoding='utf-8')

    manifest_files = list(manifest['files'])
    manifest_set = set(manifest_files)
    ir_by_path = {f['path']: f for f in ir['files']}
    probe_by_path = {f['path']: f for f in probe['files']}
    assigned_entries = [f for p in lane['packages'] for f in p['files']]
    assigned_set = set(assigned_entries)
    assigned_code = [f for f in assigned_entries if f.endswith(CODE_EXTS)]
    assigned_noncode = sorted(set(assigned_entries) - set(assigned_code))
    missing_from_manifest = sorted(assigned_set - manifest_set)

    file_to_package = {}
    for package in lane['packages']:
        for file in package['files']:
            file_to_package[file] = package

    # Dependency closure facts.
    dep_stats_by_file = {}
    outside_counter = Counter()
    unresolved = []
    bare_counter = Counter()
    for file in ir['files']:
        stats = Counter()
        outside = []
        for imp in file['imports']:
            module = imp['module']
            if module.startswith('.'):
                resolved, exists = resolve_relative(ORACLE, file['path'], module)
                if not exists:
                    stats['relative_unresolved'] += 1
                    unresolved.append({'source': file['path'], 'specifier': module, 'resolvedCandidate': resolved})
                elif resolved in manifest_set:
                    stats['relative_in_extracted_lane'] += 1
                elif resolved in assigned_set:
                    stats['relative_assigned_nonextracted'] += 1
                else:
                    stats['relative_existing_outside_lane'] += 1
                    outside.append(resolved)
                    outside_counter[resolved] += 1
            else:
                stats['bare'] += 1
                bare_counter[module] += 1
        stats['outside_distinct'] = len(set(outside))
        dep_stats_by_file[file['path']] = stats

    # Package coverage rows.
    rows = []
    package_fixture_plan = []
    all_tests = []
    all_fixtures = []
    all_support = []
    all_package_src = set()
    assigned_src_code = set()
    for package in lane['packages']:
        files = package['files']
        extracted = [f for f in files if f in ir_by_path]
        missing = [f for f in files if f not in ir_by_path]
        src_code, tests, fixtures, support, assets, locales = scan_package_files(package['source'])
        all_tests.extend(tests)
        all_fixtures.extend(fixtures)
        all_support.extend(support)
        all_package_src.update(src_code)
        assigned_src_code.update(f for f in files if f in src_code and f.endswith(CODE_EXTS))
        row = {
            'package': package['source'],
            'crate': package['crate'],
            'target_scope': package['target_scope'],
            'assignment_loc': package.get('loc', 0),
            'assigned_files': len(files),
            'assigned_code_files': sum(1 for f in files if f.endswith(CODE_EXTS)),
            'assigned_noncode_files': sum(1 for f in files if not f.endswith(CODE_EXTS)),
            'extracted_files': len(extracted),
            'missing_assigned_files': len(missing),
            'missing_assigned_file_paths': missing,
            'package_src_code_files': len(src_code),
            'unassigned_package_src_code_files': len(set(src_code) - {f for f in files if f.endswith(CODE_EXTS)}),
            'source_lines': sum(physical_lines(ORACLE / f) for f in extracted),
            'pipeline_reported_lines': sum(ir_by_path[f]['lines'] for f in extracted),
            'source_bytes': sum((ORACLE / f).stat().st_size for f in extracted),
            'imports': sum(len(ir_by_path[f]['imports']) for f in extracted),
            'exports': sum(len(ir_by_path[f]['exports']) for f in extracted),
            'interfaces_ir': sum(1 for f in extracted for d in ir_by_path[f]['declarations'] if d['kind'] == 'InterfaceDeclaration'),
            'interfaces_ast': sum(probe_by_path[f]['counts']['interfaces'] for f in extracted),
            'type_aliases_ir': sum(1 for f in extracted for d in ir_by_path[f]['declarations'] if d['kind'] == 'TypeAliasDeclaration'),
            'type_aliases_ast': sum(probe_by_path[f]['counts']['typeAliases'] for f in extracted),
            'enums_ir': sum(1 for f in extracted for d in ir_by_path[f]['declarations'] if d['kind'] == 'EnumDeclaration'),
            'classes_ir': sum(1 for f in extracted for d in ir_by_path[f]['declarations'] if d['kind'] == 'ClassDeclaration'),
            'functions_rendered': sum(1 for f in extracted for d in ir_by_path[f]['declarations'] if d['kind'] == 'FunctionDeclaration'),
            'function_declarations_ast': sum(probe_by_path[f]['counts']['functionDeclarations'] for f in extracted),
            'top_variable_functions_omitted': sum(probe_by_path[f]['top']['variableFunctionInitializers'] for f in extracted),
            'arrow_functions_ast': sum(probe_by_path[f]['counts']['arrowFunctions'] for f in extracted),
            'method_declarations_ast': sum(probe_by_path[f]['counts']['methodDeclarations'] for f in extracted),
            'constructors_ast': sum(probe_by_path[f]['counts']['constructors'] for f in extracted),
            'jsx_roots': sum(len(ir_by_path[f]['jsxRoots']) for f in extracted),
            'jsx_nodes_ast': sum(probe_by_path[f]['counts']['jsxElements'] + probe_by_path[f]['counts']['jsxSelfClosing'] + probe_by_path[f]['counts']['jsxFragments'] for f in extracted),
            'parse_errors': sum(probe_by_path[f]['parseDiagnosticCount'] for f in extracted),
            'relative_imports_in_lane': sum(dep_stats_by_file[f]['relative_in_extracted_lane'] for f in extracted),
            'relative_imports_assigned_nonextracted': sum(dep_stats_by_file[f]['relative_assigned_nonextracted'] for f in extracted),
            'relative_imports_outside_lane': sum(dep_stats_by_file[f]['relative_existing_outside_lane'] for f in extracted),
            'relative_imports_unresolved': sum(dep_stats_by_file[f]['relative_unresolved'] for f in extracted),
            'bare_imports': sum(dep_stats_by_file[f]['bare'] for f in extracted),
            'test_files': len(tests),
            'fixture_files': len(fixtures),
            'test_support_files': len(support),
            'asset_files': len(assets),
            'locale_json_files': len(locales),
        }
        rows.append(row)

        # Compact fixture selection: prefer behavior/protocol/stream/dispose/render/composition tests.
        def test_score(path):
            name = path.lower()
            score = 0
            for word in ('protocol', 'codec', 'stream', 'dispose', 'composition', 'render', 'client.spec.tsx', 'rpc', 'transport', 'format', 'locale', 'registry', 'lifecycle'):
                if word in name:
                    score += 1
            return (-score, path)
        selected_tests = sorted(tests, key=test_score)[:5]
        package_fixture_plan.append({
            'package': package['source'],
            'crate': package['crate'],
            'target_scope': package['target_scope'],
            'test_file_count': len(tests),
            'fixture_file_count': len(fixtures),
            'test_support_file_count': len(support),
            'selected_reusable_tests': selected_tests,
            'selected_reusable_fixtures': fixtures[:5],
            'locale_file_count': len(locales),
            'asset_file_count': len(assets),
        })

    # Totals.
    def rsum(key):
        return sum(row[key] for row in rows)

    ast_agg = probe['aggregate']
    ir_kind_counts = Counter(d['kind'] for f in ir['files'] for d in f['declarations'])
    imports_total = sum(len(f['imports']) for f in ir['files'])
    exports_total = sum(len(f['exports']) for f in ir['files'])

    # Interface member retention.
    interface_member_counts = Counter()
    interface_members_total = 0
    interface_members_renderable = 0
    for file in ir['files']:
        for decl in file['declarations']:
            if decl['kind'] == 'InterfaceDeclaration':
                for member in decl.get('members', []):
                    interface_member_counts[member['kind']] += 1
                    interface_members_total += 1
                    if member.get('name') and member['kind'] == 'PropertySignature':
                        interface_members_renderable += 1
    interface_members_omitted = interface_members_total - interface_members_renderable

    # Classes are present in IR but absent from both generated outputs.
    class_member_counts = Counter()
    class_count = 0
    for file in ir['files']:
        for decl in file['declarations']:
            if decl['kind'] == 'ClassDeclaration':
                class_count += 1
                for member in decl.get('members', []):
                    class_member_counts[member['kind']] += 1

    # Function parameter/signature retention.
    fn_stats = Counter()
    for file in ir['files']:
        for decl in file['declarations']:
            if decl['kind'] == 'FunctionDeclaration':
                fn_stats['functions'] += 1
                fn_stats['async'] += bool(decl.get('async'))
                fn_stats['return_type_missing'] += decl.get('returnType') is None
                for param in decl.get('params', []):
                    fn_stats['params'] += 1
                    fn_stats['optional_params'] += bool(param.get('optional'))
                    fn_stats['variadic_params'] += bool(param.get('variadic'))
                    fn_stats['default_params'] += param.get('default') is not None
                    fn_stats['untyped_params'] += param.get('type') is None
                    fn_stats['destructured_params'] += param.get('name', '').startswith(('{', '['))

    # Type rendering quality.
    alias_decls = [(file['path'], d) for file in ir['files'] for d in file['declarations'] if d['kind'] == 'TypeAliasDeclaration']
    literal_union_aliases = sum(1 for _, d in alias_decls if literal_union_values(d.get('aliasType')))
    nonliteral_union_aliases = sum(1 for _, d in alias_decls if '|' in (d.get('aliasType') or '') and not literal_union_values(d.get('aliasType')))
    alias_rust_types = [(path, d, rust_type(d.get('aliasType'))) for path, d in alias_decls]
    utility_names = {'Branded', 'Pick', 'Partial', 'Omit', 'Readonly', 'Record', 'Extract', 'NonNullable', 'ReturnType', 'Parameters'}
    utility_erased_aliases = [(p, d['name'], rt, d.get('aliasType', '')[:160]) for p, d, rt in alias_rust_types if rt in utility_names]
    serde_value_aliases = [(p, d['name']) for p, d, rt in alias_rust_types if rt == 'serde_json::Value']
    generated_aliases = re.findall(r'^pub type\s+(\w+)\s*=\s*([^;]+);', types_text, re.M)
    long_generated_alias_rhs = [(a, b.strip()) for a, b in generated_aliases if len(b.strip()) > 100]
    struct_blocks = re.findall(r'pub struct\s+\w+\s*\{\n(.*?)\n\}', types_text, re.S)
    struct_field_types = []
    for block in struct_blocks:
        for line in block.splitlines():
            match = re.search(r'pub\s+\w+\s*:\s*([^,]+),', line)
            if match:
                struct_field_types.append(match.group(1).strip())
    struct_field_type_counts = Counter(struct_field_types)

    # Duplicates in concatenated generated scope.
    duplicate_summary = {}
    for key in ('interfaces', 'typeAliases', 'functions'):
        values = [x for x in index[key] if x]
        counts = Counter(values)
        duplicates = {k: v for k, v in counts.items() if v > 1}
        duplicate_summary[key] = {
            'total': len(values),
            'unique': len(counts),
            'duplicated_names': len(duplicates),
            'excess_definitions': sum(v - 1 for v in duplicates.values()),
            'top_examples': sorted(duplicates.items(), key=lambda x: (-x[1], x[0]))[:12],
        }

    # Generated type references not defined within the concatenated skeleton. This is a static inventory,
    # not a compile check; it intentionally includes legitimate external types because dependency closure is absent.
    defined_type_names = set(re.findall(r'^pub (?:struct|enum|type)\s+(\w+)', types_text, re.M))
    body_no_comments = re.sub(r'//.*', '', types_text)
    reference_counts = Counter()
    for match in re.finditer(r'(?:pub\s+\w+\s*:\s*|=\s*)([^;\n,]+)', body_no_comments):
        for ident in re.findall(r'\b[A-Z][A-Za-z0-9_]*\b', match.group(1)):
            if ident not in ('String', 'Option', 'Vec', 'HashMap', 'HashSet', 'Value'):
                reference_counts[ident] += 1
    missing_type_refs = {k: v for k, v in reference_counts.items() if k not in defined_type_names}

    # JSX tree retention.
    def jsx_serialized_counts(node):
        element = 1 if node.get('type') in ('element', 'fragment') else 0
        expression = 1 if node.get('type') == 'expression' else 0
        for child in node.get('children', []):
            ce, cx = jsx_serialized_counts(child)
            element += ce
            expression += cx
        return element, expression
    jsx_serialized_elements = 0
    jsx_serialized_expressions = 0
    for file in ir['files']:
        for root in file['jsxRoots']:
            e, x = jsx_serialized_counts(root)
            jsx_serialized_elements += e
            jsx_serialized_expressions += x
    jsx_ast_nodes = ast_agg['jsxElements'] + ast_agg['jsxSelfClosing'] + ast_agg['jsxFragments']

    semantic = scan_semantic_patterns(manifest_files)

    aggregate = {
        'packages': len(lane['packages']),
        'target_scopes': len({p['target_scope'] for p in lane['packages']}),
        'lane_declared_loc': lane.get('loc'),
        'assigned_file_entries': len(assigned_entries),
        'unique_assigned_files': len(assigned_set),
        'assigned_code_files': len(assigned_code),
        'assigned_noncode_files': len(assigned_noncode),
        'manifest_files': len(manifest_files),
        'ir_files': len(ir['files']),
        'skeleton_source_entries': len(index['sources']),
        'missing_assigned_files': len(missing_from_manifest),
        'extraction_coverage_pct_of_all_assigned_files': pct(len(manifest_files), len(assigned_entries)),
        'extraction_coverage_pct_of_assigned_code_files': pct(len(manifest_files), len(assigned_code)),
        'package_src_code_files': len(all_package_src),
        'assigned_package_src_code_files': len(assigned_src_code),
        'unassigned_package_src_code_files': len(all_package_src - assigned_src_code),
        'assigned_package_src_coverage_pct': pct(len(assigned_src_code), len(all_package_src)),
        'source_lines_physical': rsum('source_lines'),
        'pipeline_reported_lines': rsum('pipeline_reported_lines'),
        'source_bytes': rsum('source_bytes'),
        'imports': imports_total,
        'exports_recorded_shallowly': exports_total,
        'ir_declarations_by_kind': dict(ir_kind_counts),
        'ast': ast_agg,
        'rendered': {
            'structs': len(re.findall(r'^pub struct ', types_text, re.M)),
            'enums': len(re.findall(r'^pub enum ', types_text, re.M)),
            'type_aliases': len(re.findall(r'^pub type ', types_text, re.M)),
            'functions': len(re.findall(r'^pub (?:async )?fn ', functions_text, re.M)),
            'todo_bodies': functions_text.count('todo!'),
            'component_source_blocks': len(re.findall(r'^// source: ', components_text, re.M)),
        },
        'fidelity': {
            'top_level_interface_extraction_pct': pct(ir_kind_counts['InterfaceDeclaration'], sum(f['top']['interfaces'] for f in probe['files'])),
            'all_interface_extraction_pct': pct(ir_kind_counts['InterfaceDeclaration'], ast_agg['interfaces']),
            'top_level_type_alias_extraction_pct': pct(ir_kind_counts['TypeAliasDeclaration'], sum(f['top']['typeAliases'] for f in probe['files'])),
            'all_type_alias_extraction_pct': pct(ir_kind_counts['TypeAliasDeclaration'], ast_agg['typeAliases']),
            'top_level_function_extraction_pct': pct(ir_kind_counts['FunctionDeclaration'], ast_agg['topFunctionDeclarations']),
            'all_function_declaration_extraction_pct': pct(ir_kind_counts['FunctionDeclaration'], ast_agg['functionDeclarations']),
            'jsx_outermost_root_extraction_pct': pct(sum(len(f['jsxRoots']) for f in ir['files']), ast_agg['jsxRootCount']),
            'jsx_element_fragment_nodes_serialized_pct': pct(jsx_serialized_elements, jsx_ast_nodes),
        },
        'interface_members': {
            'total': interface_members_total,
            'renderable_property_signatures': interface_members_renderable,
            'omitted': interface_members_omitted,
            'omitted_pct': pct(interface_members_omitted, interface_members_total),
            'by_kind': dict(interface_member_counts),
        },
        'classes': {
            'classes_in_ir': class_count,
            'class_skeleton_blocks': 0,
            'members_by_kind': dict(class_member_counts),
        },
        'functions': dict(fn_stats),
        'type_rendering': {
            'source_type_aliases': len(alias_decls),
            'literal_union_aliases_rendered_as_enums': literal_union_aliases,
            'nonliteral_union_aliases': nonliteral_union_aliases,
            'utility_type_erased_aliases': len(utility_erased_aliases),
            'aliases_rendered_as_serde_json_value': len(serde_value_aliases),
            'generated_alias_rhs_over_100_chars': len(long_generated_alias_rhs),
            'struct_fields': len(struct_field_types),
            'struct_fields_direct_serde_json_value': struct_field_type_counts.get('serde_json::Value', 0),
            'struct_fields_option_serde_json_value': struct_field_type_counts.get('Option<serde_json::Value>', 0),
            'struct_fields_void_type': struct_field_type_counts.get('Void', 0),
            'struct_fields_readonly_type': struct_field_type_counts.get('Readonly', 0) + struct_field_type_counts.get('Option<Readonly>', 0),
            'undefined_capitalized_type_reference_count_in_generated_scope': sum(missing_type_refs.values()),
            'undefined_capitalized_type_reference_distinct': len(missing_type_refs),
        },
        'duplicates': duplicate_summary,
        'dependencies': {
            'relative_in_extracted_lane': sum(s['relative_in_extracted_lane'] for s in dep_stats_by_file.values()),
            'relative_assigned_nonextracted': sum(s['relative_assigned_nonextracted'] for s in dep_stats_by_file.values()),
            'relative_existing_outside_lane': sum(s['relative_existing_outside_lane'] for s in dep_stats_by_file.values()),
            'relative_unresolved': sum(s['relative_unresolved'] for s in dep_stats_by_file.values()),
            'bare_imports': sum(s['bare'] for s in dep_stats_by_file.values()),
            'distinct_existing_outside_lane_files': len(outside_counter),
            'distinct_bare_modules': len(bare_counter),
        },
        'jsx': {
            'outermost_roots': sum(len(f['jsxRoots']) for f in ir['files']),
            'files_with_jsx_roots': sum(1 for f in probe['files'] if f['jsxRootCount'] > 0),
            'ast_element_fragment_nodes': jsx_ast_nodes,
            'serialized_element_fragment_nodes': jsx_serialized_elements,
            'element_fragment_nodes_hidden_inside_opaque_expressions': jsx_ast_nodes - jsx_serialized_elements,
            'ast_jsx_expressions': ast_agg['jsxExpressions'],
            'serialized_expression_nodes': jsx_serialized_expressions,
        },
        'tests_oracles': {
            'test_files': len(all_tests),
            'fixture_files': len(all_fixtures),
            'test_support_files': len(all_support),
            'packages_with_zero_test_files': sum(1 for row in rows if row['test_files'] == 0),
        },
        'semantic_scan': {k: {'files': v['files'], 'matches': v['matches']} for k, v in semantic.items()},
        'parse_diagnostics': {
            'files_with_parse_diagnostics': ast_agg['filesWithParseDiagnostics'],
            'total_parse_diagnostics': sum(f['parseDiagnosticCount'] for f in probe['files']),
        },
    }

    # Evidence snippets for high-signal examples.
    def generated_snippet(token, radius=360):
        pos = types_text.find(token)
        if pos < 0:
            pos = functions_text.find(token)
        source = types_text if types_text.find(token) >= 0 else functions_text
        if pos < 0:
            return ''
        return source[pos:pos + radius].replace('\n', ' ')[:radius]

    evidence_examples = {
        'branded_type_source': line_snippet('packages/experimental/client-ui-forge/src/types.ts', r'export type ForgeLensId'),
        'tagged_union_source': line_snippet('packages/experimental/client-ui-forge/src/types.ts', r'export type ForgeLensSource'),
        'diff_union_source': line_snippet('packages/experimental/client-ui-forge/src/client/diff-rows.ts', r'export type DiffRow'),
        'async_generator_source': line_snippet('packages/experimental/client-ui-forge/src/client/mount.ts', r'async function\* frames'),
        'dispose_source': line_snippet('packages/experimental/client-ui-forge/src/client/mount.ts', r'return Object\.assign\(frames\(\)'),
        'worker_source': line_snippet('packages/experimental/browser-use-stagehand-native/src/worker-client.ts', r'new Worker'),
        'session_format_source': line_snippet('packages/experimental/deepseek-chat-import/src/importer.ts', r'SESSION_FORMAT_VERSION'),
        'event_map_source': line_snippet('packages/experimental/hook-protocol/src/types.ts', r'interface SessionEventMap'),
        'zod_source': line_snippet('packages/experimental/browser-use-stagehand-native/src/worker-rpc.ts', r'z\.object'),
        'generated_forge_lens_source': generated_snippet('pub type ForgeLensSource ='),
        'generated_forge_lens_id': generated_snippet('pub type ForgeLensId ='),
    }

    unhandled = [
        {
            'id': 'SKELETON-TYPE-ERASURE', 'severity': 'critical', 'category': 'skeleton/rendering gap',
            'title': 'Rust type synthesis erases utility types, generics, tagged unions and function types into undefined or concatenated identifiers',
            'count': len(utility_erased_aliases), 'denominator': len(alias_decls), 'percentage': pct(len(utility_erased_aliases), len(alias_decls)),
            'evidence': [evidence_examples['branded_type_source'], evidence_examples['tagged_union_source'], {'generatedSnippet': evidence_examples['generated_forge_lens_source']}, {'generatedSnippet': evidence_examples['generated_forge_lens_id']}],
            'pipeline_evidence': 'rust/tools/ts2rust-skeleton.mjs lines 30-53 strips generic arguments with t.replace(/<.*$/, "") and upper-camels unknown type expressions; lines 89-97 render non-literal aliases as that single type.',
            'impact': 'Branded opaque ids, Pick/Omit/Partial/Extract shapes and discriminated object unions are not merely approximate; many rendered names are meaningless concatenations that cannot guide correct Rust serde design.',
            'recommendation': 'Represent TypeScript utility types structurally, preserve generic parameters/arguments, parse union/object type nodes instead of text concatenation, and emit explicit unsupported-type diagnostics.'
        },
        {
            'id': 'DEPENDENCY-CLOSURE-MISSING', 'severity': 'critical', 'category': 'extractor coverage gap',
            'title': 'Lane bundle omits existing relative-import source dependencies and does not warn',
            'count': aggregate['dependencies']['relative_existing_outside_lane'], 'denominator': imports_total, 'percentage': pct(aggregate['dependencies']['relative_existing_outside_lane'], imports_total),
            'evidence': [
                {'source': 'packages/experimental/claude-code-mods/src/api.ts', 'line': 17, 'import': './types.ts', 'resolvedOutsideLane': 'packages/experimental/claude-code-mods/src/types.ts'},
                {'source': 'packages/experimental/client-ui-forge/src/client/ChangesTab.tsx', 'line': 59, 'import': './locales.ts', 'resolvedOutsideLane': 'packages/experimental/client-ui-forge/src/client/locales.ts'},
                {'distinctOutsideLaneFiles': len(outside_counter), 'topOutsideLaneFiles': outside_counter.most_common(8)},
            ],
            'pipeline_evidence': 'rust/tools/ts2rust_bundle.py lines 50-60 passes only assigned files to the extractor; no dependency closure or post-import validation exists.',
            'impact': 'Types and values imported from 140 existing files are invisible in the IR, so generated type references cannot be resolved or faithfully converted from the bundle alone.',
            'recommendation': 'Either close over local imports recursively or emit a machine-readable missing-dependency report separated into lane-assignment exclusions and true external dependencies.'
        },
        {
            'id': 'CLASSES-NOT-RENDERED', 'severity': 'critical', 'category': 'skeleton/rendering gap',
            'title': 'All classes and class members are absent from generated Rust skeletons',
            'count': class_count, 'denominator': class_count, 'percentage': 100.0, 'rendered_percentage': 0.0,
            'evidence': [{'classesInIr': class_count, 'classMembersByKind': dict(class_member_counts), 'classSkeletonBlocks': 0}, line_snippet('packages/experimental/browser-use-stagehand-native/src/error.ts', r'export class StagehandError')],
            'pipeline_evidence': 'rust/tools/ts2rust-extract.mjs lines 117-119 captures class declarations/members in IR, but rust/tools/ts2rust-skeleton.mjs lines 117-121 handles only interfaces, enums, aliases and standalone functions.',
            'impact': 'Constructors, ownership, private state, inheritance, accessors, disposal methods and 744 class methods require fully manual reconstruction with no skeleton checklist.',
            'recommendation': 'Render class inventory units with fields, constructors, methods, heritage, visibility and disposal hooks even if bodies remain todo.'
        },
        {
            'id': 'INTERFACE-MEMBERS-OMITTED', 'severity': 'high', 'category': 'skeleton/rendering gap',
            'title': 'Interface method, index and call signatures are silently dropped from generated structs',
            'count': interface_members_omitted, 'denominator': interface_members_total, 'percentage': pct(interface_members_omitted, interface_members_total),
            'evidence': [{'byKind': dict(interface_member_counts)}, line_snippet('packages/experimental/client-ui-forge/src/types.ts', r'classify\(')],
            'pipeline_evidence': 'rust/tools/ts2rust-skeleton.mjs lines 59-66 renders only members whose kind is PropertySignature.',
            'impact': 'Public service seams become data-only structs; method contracts, index signatures and callable interfaces disappear from the mechanical conversion surface.',
            'recommendation': 'Render method signatures as trait methods or explicit unsupported entries and preserve index/call signatures in a typed gap report.'
        },
        {
            'id': 'TYPE-PARAMETERS-DROPPED', 'severity': 'high', 'category': 'extractor and skeleton gap',
            'title': 'Generic type parameters are not captured or rendered',
            'count': ast_agg['interfaceTypeParameters'] + ast_agg['typeAliasTypeParameters'] + ast_agg['classTypeParameters'] + ast_agg['functionTypeParameters'] + ast_agg['methodTypeParameters'],
            'denominator': None, 'percentage': None,
            'evidence': [{'interfaces': ast_agg['interfaceTypeParameters'], 'typeAliases': ast_agg['typeAliasTypeParameters'], 'classes': ast_agg['classTypeParameters'], 'functions': ast_agg['functionTypeParameters'], 'methods': ast_agg['methodTypeParameters']}, line_snippet('packages/experimental/inspector/src/shared/identity.ts', r'InspectorId<')],
            'pipeline_evidence': 'rust/tools/ts2rust-extract.mjs lines 75-94 extracts parameters and members but never node.typeParameters; rendering in rust/tools/ts2rust-skeleton.mjs therefore has no generic inputs.',
            'impact': 'Type safety and variance information is lost precisely where Rust conversion most needs explicit ownership and parameterization decisions.',
            'recommendation': 'Add type parameter names, constraints, defaults and use sites to the IR and render Rust generic placeholders or explicit gaps.'
        },
        {
            'id': 'DUPLICATE-CONCATENATED-DEFINITIONS', 'severity': 'high', 'category': 'skeleton/rendering gap',
            'title': 'Single concatenated output contains duplicate Rust type/function names across unrelated crates',
            'count': duplicate_summary['functions']['excess_definitions'] + duplicate_summary['interfaces']['excess_definitions'] + duplicate_summary['typeAliases']['excess_definitions'],
            'denominator': duplicate_summary['functions']['total'] + duplicate_summary['interfaces']['total'] + duplicate_summary['typeAliases']['total'],
            'percentage': pct(duplicate_summary['functions']['excess_definitions'] + duplicate_summary['interfaces']['excess_definitions'] + duplicate_summary['typeAliases']['excess_definitions'], duplicate_summary['functions']['total'] + duplicate_summary['interfaces']['total'] + duplicate_summary['typeAliases']['total']),
            'evidence': [{'duplicateSummary': duplicate_summary}],
            'pipeline_evidence': 'rust/tools/ts2rust-skeleton.mjs lines 114-127 concatenates every lane file into one types.generated.rs and one functions.generated.rs without modules, crate names or target_scope namespacing.',
            'impact': 'Even valid individual translations collide (for example apply 27 times, NodeFace 19 times, Config 17 times), preventing skeleton compilation or direct per-crate use.',
            'recommendation': 'Generate one module per source package/crate/target scope and include package/crate ownership in skeleton-index.json.'
        },
        {
            'id': 'GENERATOR-STREAM-SEMANTICS', 'severity': 'high', 'category': 'semantic conversion risk amplified by skeleton gap',
            'title': 'Async generators and stream lifecycles are rendered as ordinary async functions or not represented',
            'count': ast_agg['generatorFunctions'], 'denominator': ast_agg['functionDeclarations'] + ast_agg['methodDeclarations'] + ast_agg['functionExpressions'], 'percentage': pct(ast_agg['generatorFunctions'], ast_agg['functionDeclarations'] + ast_agg['methodDeclarations'] + ast_agg['functionExpressions']),
            'evidence': [evidence_examples['async_generator_source'], evidence_examples['dispose_source'], {'asyncGeneratorFunctions': ast_agg['asyncGeneratorFunctions'], 'yieldExpressions': ast_agg['yieldExpressions'], 'forAwaitOrStreamPattern': semantic['async_streams_generators']}],
            'pipeline_evidence': 'rust/tools/ts2rust-extract.mjs line 116 records only an async boolean; it does not record asteriskToken/generator kind. rust/tools/ts2rust-skeleton.mjs line 104 emits async fn based only on that boolean.',
            'impact': 'Rust conversion must choose streams, cancellation, buffering, backpressure and disposal semantics; the skeleton actively obscures the distinction.',
            'recommendation': 'Capture generator/async-generator flags and yield types in IR; render stream-oriented conversion units rather than async fn signatures.'
        },
        {
            'id': 'VARIABLE-FUNCTIONS-OMITTED', 'severity': 'medium', 'category': 'skeleton/rendering gap',
            'title': 'Top-level arrow/function expressions assigned to variables are present only as initializers, never as rendered function units',
            'count': ast_agg['topVariableFunctionInitializers'], 'denominator': ast_agg['topVariableFunctionInitializers'] + ast_agg['topFunctionDeclarations'], 'percentage': pct(ast_agg['topVariableFunctionInitializers'], ast_agg['topVariableFunctionInitializers'] + ast_agg['topFunctionDeclarations']),
            'evidence': [{'topVariableFunctionInitializers': ast_agg['topVariableFunctionInitializers'], 'exportedVariableFunctionInitializers': ast_agg['exportedVariableFunctionInitializers']}],
            'pipeline_evidence': 'rust/tools/ts2rust-skeleton.mjs lines 99-106 has a VariableStatement branch that immediately returns null.',
            'impact': 'Helper closures and component/function objects are absent from the function checklist even when they contain meaningful behavior.',
            'recommendation': 'Render named variable function initializers as function units with variable binding context.'
        },
        {
            'id': 'FUNCTION-PARAMETER-DETAILS-DROPPED', 'severity': 'medium', 'category': 'skeleton/rendering gap',
            'title': 'Optional, variadic, default and destructured parameter semantics are dropped from rendered signatures',
            'count': fn_stats['optional_params'] + fn_stats['variadic_params'] + fn_stats['default_params'] + fn_stats['destructured_params'],
            'denominator': fn_stats['params'], 'percentage': pct(fn_stats['optional_params'] + fn_stats['variadic_params'] + fn_stats['default_params'] + fn_stats['destructured_params'], fn_stats['params']),
            'evidence': [dict(fn_stats)],
            'pipeline_evidence': 'rust/tools/ts2rust-skeleton.mjs line 102 renders only snake(name): rustType(type); it ignores optional, variadic, default and object/array binding shape.',
            'impact': 'Call semantics and overload-like behavior must be rediscovered manually from bodies; incorrect arity or defaulting is likely.',
            'recommendation': 'Render parameter metadata into explicit conversion notes or typed Rust patterns.'
        },
        {
            'id': 'MODULE-AUGMENTATION-OPAQUE', 'severity': 'high', 'category': 'extractor coverage gap',
            'title': 'Nested module augmentation members are opaque text rather than typed declarations',
            'count': ast_agg['interfaces'] - ir_kind_counts['InterfaceDeclaration'] + ast_agg['typeAliases'] - ir_kind_counts['TypeAliasDeclaration'],
            'denominator': ast_agg['interfaces'] + ast_agg['typeAliases'], 'percentage': pct(ast_agg['interfaces'] - ir_kind_counts['InterfaceDeclaration'] + ast_agg['typeAliases'] - ir_kind_counts['TypeAliasDeclaration'], ast_agg['interfaces'] + ast_agg['typeAliases']),
            'evidence': [evidence_examples['event_map_source'], {'moduleDeclarationsTopLevel': sum(f['top']['moduleDeclarations'] for f in probe['files']), 'nestedInterfaces': ast_agg['interfaces'] - ir_kind_counts['InterfaceDeclaration'], 'nestedTypeAliases': ast_agg['typeAliases'] - ir_kind_counts['TypeAliasDeclaration']}],
            'pipeline_evidence': 'rust/tools/ts2rust-extract.mjs lines 121-123 stores ModuleDeclaration moduleBody as raw text and does not recursively extract contained declarations.',
            'impact': 'Typed event maps and service augmentation are easy to miss, yet they define cross-plugin wire/session contracts.',
            'recommendation': 'Recursively extract module bodies with provenance for declaration merging.'
        },
        {
            'id': 'JSX-EXPRESSION-OPACITY', 'severity': 'high', 'category': 'extractor/UI coverage gap',
            'title': 'JSX roots are detected, but nearly half of element/fragment nodes are hidden inside opaque expressions',
            'count': jsx_ast_nodes - jsx_serialized_elements, 'denominator': jsx_ast_nodes, 'percentage': pct(jsx_ast_nodes - jsx_serialized_elements, jsx_ast_nodes),
            'evidence': [{'jsx': aggregate['jsx']}, line_snippet('packages/experimental/client-ui-forge/src/client/DiffFile.tsx', r'return \(')],
            'pipeline_evidence': 'rust/tools/ts2rust-extract.mjs lines 50-64 serializes JSX expressions as raw text and lines 67-72 stop descending after each outer root.',
            'impact': 'Conditional/repeated GPUI composition cannot be reconstructed node-by-node from components.generated.jsxmap alone.',
            'recommendation': 'Recursively encode JSX inside JSX expression containers while preserving expression boundaries and provenance.'
        },
        {
            'id': 'NONCODE-ASSETS-EXCLUDED', 'severity': 'high', 'category': 'extractor coverage gap',
            'title': 'Assigned CSS modules are silently excluded from the bundle',
            'count': len(missing_from_manifest), 'denominator': len(assigned_entries), 'percentage': pct(len(missing_from_manifest), len(assigned_entries)),
            'evidence': [{'missingAssignedFiles': missing_from_manifest, 'relativeImportsToAssignedNonExtracted': aggregate['dependencies']['relative_assigned_nonextracted']}],
            'pipeline_evidence': 'rust/tools/ts2rust_bundle.py line 50 filters to .ts/.tsx/.js/.mjs and line 66 reports the filtered list as the bundle manifest without an exclusion list.',
            'impact': 'UI conversion loses exact layout/style evidence despite lanes.json explicitly assigning those files.',
            'recommendation': 'Include noncode assets as opaque asset records with bytes/hash/path and link CSS imports to importing components.'
        },
        {
            'id': 'EXPORTS-SHALLOW', 'severity': 'medium', 'category': 'extractor coverage gap',
            'title': 'Re-export bindings are not structurally decoded',
            'count': ir_kind_counts['ExportDeclaration'], 'denominator': ir_kind_counts['ExportDeclaration'], 'percentage': 100.0,
            'evidence': [{'exportDeclarations': ir_kind_counts['ExportDeclaration'], 'exportAssignments': ir_kind_counts['ExportAssignment'], 'shallowExportEntries': exports_total}],
            'pipeline_evidence': 'rust/tools/ts2rust-extract.mjs lines 102-126 pushes declaration.name ?? declaration.kind into exports but never parses ExportDeclaration named bindings or module specifiers.',
            'impact': 'Public API surface and crate re-export composition cannot be mechanically determined.',
            'recommendation': 'Extract export clauses, aliases, type-only flags, and source modules.'
        },
        {
            'id': 'NUMBER-TO-F64', 'severity': 'medium', 'category': 'semantic conversion risk amplified by rendering',
            'title': 'Every TypeScript number is rendered as f64',
            'count': struct_field_type_counts.get('f64', 0), 'denominator': len(struct_field_types), 'percentage': pct(struct_field_type_counts.get('f64', 0), len(struct_field_types)),
            'evidence': [{'directStructF64Fields': struct_field_type_counts.get('f64', 0)}, line_snippet('packages/experimental/client-ui-forge/src/types.ts', r'readonly start: number')],
            'pipeline_evidence': 'rust/tools/ts2rust-skeleton.mjs line 37 maps number/integer/float/double uniformly to f64.',
            'impact': 'Integer identifiers, byte sizes, timestamps, counts and protocol numeric bounds lose exactness and validation semantics.',
            'recommendation': 'Use semantic oracle evidence/tests to select integer/finite types and preserve numeric constraints in IR comments/metadata.'
        },
        {
            'id': 'TEST-ORACLE-NOT-INTEGRATED', 'severity': 'high', 'category': 'missing test/oracle evidence',
            'title': 'Pipeline output has no oracle/test binding, and three assigned packages have no package test files',
            'count': len(ir['files']), 'denominator': len(ir['files']), 'percentage': 100.0,
            'evidence': [{'sourceFilesWithoutOracleBinding': len(ir['files']), 'laneTestFilesAvailable': len(all_tests), 'laneFixtureFilesAvailable': len(all_fixtures), 'packagesWithZeroTestFiles': [row['package'] for row in rows if row['test_files'] == 0]}],
            'pipeline_evidence': 'rust/tools/ts2rust_bundle.py lines 62-70 writes only IR, skeletons and a file manifest; no test, fixture, snapshot, or expected-output linkage is generated.',
            'impact': 'A converter cannot determine which TypeScript behavior test or snapshot proves a generated Rust unit, so mechanical conversion can drift without an objective acceptance gate.',
            'recommendation': 'Add a machine-readable oracle map per package/target scope with relevant tests, fixtures, snapshots and required validation commands; treat packages with no tests as explicit evidence gaps.'
        },
        {
            'id': 'NO-DECLARATION-PROVENANCE', 'severity': 'medium', 'category': 'missing oracle evidence',
            'title': 'IR declarations have no line/column provenance',
            'count': sum(len(f['declarations']) for f in ir['files']), 'denominator': sum(len(f['declarations']) for f in ir['files']), 'percentage': 100.0,
            'evidence': [{'declarations': sum(len(f['declarations']) for f in ir['files'])}],
            'pipeline_evidence': 'rust/tools/ts2rust-extract.mjs lines 101-124 records path/kind/name/text but no start/end positions.',
            'impact': 'Conversion findings cannot be traced mechanically back to exact source locations; reviewers must re-search large files.',
            'recommendation': 'Add start/end line and character offsets for every declaration/import/JSX root.'
        },
        {
            'id': 'LINE-COUNT-OFF-BY-ONE', 'severity': 'low', 'category': 'extractor metadata gap',
            'title': 'Pipeline-reported line count is one greater than physical splitlines count for every trailing-newline file',
            'count': sum(1 for f in ir['files'] if physical_lines(ORACLE / f['path']) + 1 == f['lines']), 'denominator': len(ir['files']), 'percentage': pct(sum(1 for f in ir['files'] if physical_lines(ORACLE / f['path']) + 1 == f['lines']), len(ir['files'])),
            'evidence': [{'physicalLines': aggregate['source_lines_physical'], 'pipelineReportedLines': aggregate['pipeline_reported_lines']}],
            'pipeline_evidence': 'rust/tools/ts2rust-extract.mjs line 101 uses source.split("\\n").length.',
            'impact': 'Minor, but invalidates exact line-count metrics if consumers treat them as physical lines.',
            'recommendation': 'Use splitlines semantics or document trailing-empty counting.'
        },
    ]

    # Semantic risk register.
    risk_rows = [
        ('branded_or_opaque_types', 'high', 'Opaque branded ids must become newtypes or validation-aware wrappers, not raw String/f64 or erased Branded aliases.', [evidence_examples['branded_type_source'], line_snippet('packages/experimental/forge/src/types.ts', r'ChangeRequestKey')]),
        ('zod_runtime_schemas', 'critical', 'zod schemas carry runtime validation and inference; serde derives alone do not reproduce refinements, defaults, discriminated unions, or error behavior.', [evidence_examples['zod_source'], line_snippet('packages/experimental/browser-use-stagehand-native/src/worker-rpc.ts', r'z\.discriminatedUnion|z\.object')]),
        ('async_streams_generators', 'critical', 'Async iterables/generators encode stream cardinality, cancellation, backpressure and disposal; Rust async fn signatures are insufficient.', [evidence_examples['async_generator_source'], line_snippet('packages/test-support/llm-replay/src/index.ts', r'async function\* replayEntry')]),
        ('class_lifecycle_disposal', 'critical', 'ctx.effect/ctx.on disposal order, AbortController lifetime, reference release and close/dispose methods determine correctness under reload/shutdown.', [evidence_examples['dispose_source'], line_snippet('packages/experimental/browser-use-stagehand-native/src/index.ts', r'resources\.dispose')]),
        ('plugin_registration_effects', 'high', 'Cordis plugin registration is effectful and ordering/disposal-sensitive; extracting functions as pure Rust fns loses the runtime composition contract.', [line_snippet('packages/experimental/auto-review/src/index.ts', r'export function apply'), line_snippet('packages/experimental/auto-review/src/index.ts', r'ctx\.effect')]),
        ('error_typing', 'high', 'HarnessError codes, typed expected failures, throws and catch unknown require a Rust error taxonomy rather than serde_json::Value or anyhow-only conversion.', [line_snippet('packages/experimental/browser-use-stagehand-native/src/error.ts', r'export class StagehandError'), line_snippet('packages/experimental/auto-review/src/index.ts', r'throw new Error')]),
        ('event_maps_module_augmentation', 'high', 'Declaration merging/event maps are cross-package typed contracts; Rust needs explicit event enums/registries and merge provenance.', [evidence_examples['event_map_source'], line_snippet('packages/experimental/webhook/src/types.ts', r'WebhookEventMap')]),
        ('persistence_formats', 'critical', 'Session/export/schema versions are durable wire formats; field renames, optionality and version gates must be exact.', [evidence_examples['session_format_source'], line_snippet('packages/experimental/deepseek-chat-import/src/format.ts', r'SUPPORTED_EXPORT_FORMAT_VERSION')]),
        ('localization_assets', 'high', 'React copy, locale dictionaries, CSS modules and assets are user-visible behavior; GPUI conversion must carry exact keys, plural/select behavior, styles and asset bytes.', [{'missingCssAssignments': missing_from_manifest}, line_snippet('packages/experimental/client-ui-forge/src/client/Band.tsx', r'import css') or line_snippet('packages/experimental/client-ui-claude-code-mods/src/client/Band.tsx', r'import css')]),
        ('process_wire_boundaries', 'critical', 'Workers, child processes, WebSocket/CDP, postMessage and JSON/RPC framing are trust and serialization boundaries that cannot be inferred from type-only skeletons.', [evidence_examples['worker_source'], line_snippet('packages/experimental/inspector/src/host/bridge/controller.ts', r'new Worker|MessageChannel')]),
    ]
    risk_register = []
    for key, severity, statement, examples in risk_rows:
        scan = semantic[key]
        risk_register.append({
            'risk': key,
            'severity': severity,
            'files_with_pattern': scan['files'],
            'pattern_matches': scan['matches'],
            'why_it_matters': statement,
            'exact_examples': [x for x in examples if x] + scan['examples'][:3],
            'detection_pattern': scan['pattern'],
        })

    # Fixture plan.
    high_confidence_snapshots = [
        'snapshots/session/headless-auto-review',
        'snapshots/web/auto-review-denial',
        'snapshots/session/browser-use-stagehand-native',
        'snapshots/session/claude-code-mods',
        'snapshots/session/computer-use-cua-driver-native',
        'snapshots/web/deepseek-chat-import',
        'snapshots/web/session-inspector',
        'snapshots/session/timeline-follow-chat',
        'snapshots/session/timeline-plan',
        'snapshots/session/session-query-spill',
        'snapshots/session/product-subagent-oar',
        'snapshots/session/terminal-panel-tools',
        'snapshots/session/pty-tools-sandbox-backend',
        'snapshots/session/worktree',
    ] + [f'snapshots/session/{name}' for name in (
        'hook-cc-invalid-matcher', 'hook-cc-posttool-block', 'hook-cc-posttool-context', 'hook-cc-pretool-ask', 'hook-cc-pretool-deny',
        'hook-cc-promptsubmit-block', 'hook-cc-promptsubmit-context', 'hook-cc-stop-continue',
        'hook-codex-invalid-matcher', 'hook-codex-posttool-block', 'hook-codex-posttool-context', 'hook-codex-pretool-block',
        'hook-codex-promptsubmit-block', 'hook-codex-promptsubmit-context', 'hook-codex-stop-continue') if (ORACLE / 'snapshots/session' / name).is_dir()]
    high_confidence_snapshots = [x for x in high_confidence_snapshots if (ORACLE / x).is_dir()]
    fixture_plan = {
        'schema': 'vm3-oracle-fixture-plan-v1',
        'lane': LANE,
        'principles': [
            'Reuse TypeScript tests as behavioral oracles; do not copy large fixture bodies into migration artifacts.',
            'Prioritize pure protocol/codec/format tests for mechanical parity, then lifecycle/stream/disposal tests, then client render/locale tests.',
            'For every Rust unit, record which oracle test and expected output validates it before marking conversion complete.',
        ],
        'totals': aggregate['tests_oracles'],
        'high_confidence_snapshot_directories': high_confidence_snapshots,
        'packages': package_fixture_plan,
        'priority_oracles': [
            {'risk': 'async streams/rpc', 'tests': ['packages/test-support/remote-mock/tests/streams.client.spec.ts', 'packages/test-support/remote-mock/tests/rpc.client.spec.ts', 'packages/experimental/webworker-runtime/tests/transport/tunnel-server.spec.ts']},
            {'risk': 'durable format', 'tests': ['packages/test-support/llm-replay/tests/session-format-corpus.spec.ts', 'packages/test-support/session-snapshot/tests/manifest.spec.ts', 'packages/experimental/deepseek-chat-import/tests/importer.host.spec.ts']},
            {'risk': 'lifecycle/disposal', 'tests': ['packages/experimental/inspector/tests/dispose.host.spec.ts', 'packages/experimental/client-ui-forge/tests/states.host.spec.ts', 'packages/experimental/liveshare/tests/viewer-stream-batching.spec.ts']},
            {'risk': 'UI/render/locale', 'tests': ['packages/experimental/client-ui-forge/tests/components.client.spec.tsx', 'packages/experimental/client-ui-stats/tests/stats-view.client.spec.tsx', 'packages/experimental/timeline/tests/locales.client.spec.ts']},
            {'risk': 'wire/worker boundary', 'tests': ['packages/experimental/browser-use-stagehand-native/tests/worker-protocol.spec.ts', 'packages/experimental/browser-use-stagehand-native/tests/worker-client.spec.ts', 'packages/experimental/inspector/tests/bootstrap-route.host.spec.ts']},
        ],
    }

    # Write CSV.
    csv_fields = [
        'package', 'crate', 'target_scope', 'assignment_loc', 'assigned_files', 'assigned_code_files', 'assigned_noncode_files',
        'extracted_files', 'missing_assigned_files', 'package_src_code_files', 'unassigned_package_src_code_files',
        'source_lines', 'pipeline_reported_lines', 'source_bytes', 'imports', 'exports', 'interfaces_ir', 'interfaces_ast',
        'type_aliases_ir', 'type_aliases_ast', 'enums_ir', 'classes_ir', 'functions_rendered', 'function_declarations_ast',
        'top_variable_functions_omitted', 'arrow_functions_ast', 'method_declarations_ast', 'constructors_ast', 'jsx_roots',
        'jsx_nodes_ast', 'parse_errors', 'relative_imports_in_lane', 'relative_imports_assigned_nonextracted',
        'relative_imports_outside_lane', 'relative_imports_unresolved', 'bare_imports', 'test_files', 'fixture_files',
        'test_support_files', 'asset_files', 'locale_json_files'
    ]
    with (ARTIFACT_DIR / 'crate-unit-coverage.csv').open('w', newline='', encoding='utf-8') as fh:
        writer = csv.DictWriter(fh, fieldnames=csv_fields)
        writer.writeheader()
        for row in rows:
            writer.writerow({key: row[key] for key in csv_fields})

    quality = {
        'schema': 'vm3-ts2rust-conversion-quality-v1',
        'lane': LANE,
        'generated_at': datetime.now(timezone.utc).isoformat(),
        'baseline': {
            'rewrite_commit': git_head(REWRITE),
            'required_rewrite_commit': '4e26708c6b',
            'oracle_root': str(ORACLE),
            'rewrite_root': str(REWRITE),
            'typescript_version': ast_agg['typescriptVersion'],
        },
        'command': COMMAND,
        'outputs_examined': ['bundle-manifest.json', 'ts2rust-ir.json', 'skeleton-index.json', 'types.generated.rs', 'functions.generated.rs', 'components.generated.jsxmap'],
        'aggregate': aggregate,
        'missing_assigned_files': missing_from_manifest,
        'top_outside_lane_dependencies': [{'path': path, 'importCount': count} for path, count in outside_counter.most_common(25)],
        'unresolved_relative_imports': unresolved[:25],
        'top_bare_imports': [{'module': mod, 'count': count} for mod, count in bare_counter.most_common(25)],
        'per_package': rows,
    }
    (ARTIFACT_DIR / 'conversion-quality.json').write_text(json.dumps(quality, indent=2) + '\n', encoding='utf-8')
    (ARTIFACT_DIR / 'unhandled-constructs.json').write_text(json.dumps({'schema': 'vm3-unhandled-constructs-v1', 'lane': LANE, 'items': unhandled}, indent=2) + '\n', encoding='utf-8')
    (ARTIFACT_DIR / 'oracle-fixture-plan.json').write_text(json.dumps(fixture_plan, indent=2) + '\n', encoding='utf-8')

    # Markdown semantic risk register.
    lines = [
        '# Semantic conversion risks — experimental-b', '',
        'This register is generated from exact source scans of the 509 extracted lane files. Counts are pattern-based evidence counts, not proof that every occurrence is hard; the cited examples are representative and reproducible.', '',
        '| Risk | Severity | Files | Matches | Conversion consequence |', '|---|---:|---:|---:|---|'
    ]
    for risk in risk_register:
        lines.append(f"| `{risk['risk']}` | {risk['severity']} | {risk['files_with_pattern']} | {risk['pattern_matches']} | {risk['why_it_matters']} |")
    lines.append('')
    for risk in risk_register:
        lines += [f"## {risk['risk']} — {risk['severity']}", '', risk['why_it_matters'], '', 'Evidence:']
        for ex in risk['exact_examples'][:8]:
            if 'path' in ex and ex.get('line'):
                lines.append(f"- `{ex['path']}:{ex['line']}` — `{ex.get('snippet','')}`")
            else:
                lines.append(f"- `{json.dumps(ex, ensure_ascii=False)[:220]}`")
        lines.append('')
    lines += [
        '## Cross-cutting interpretation', '',
        '- The IR preserves full top-level statement text, so many bodies are not irretrievably lost. The risk is that the generated Rust skeletons do not surface the semantics as conversion units, which makes manual re-reading unavoidable.',
        '- Zod validation, branded types, durable formats and process/worker wire boundaries require explicit Rust design and oracle tests before implementation migration.',
        '- UI conversion requires locale dictionaries, CSS modules and asset files in addition to JSX structure; the current bundle excludes all eight assigned CSS modules.',
    ]
    (ARTIFACT_DIR / 'semantic-conversion-risks.md').write_text('\n'.join(lines) + '\n', encoding='utf-8')

    # README report.
    critical = sum(1 for x in unhandled if x['severity'] == 'critical')
    high = sum(1 for x in unhandled if x['severity'] == 'high')
    medium = sum(1 for x in unhandled if x['severity'] == 'medium')
    low = sum(1 for x in unhandled if x['severity'] == 'low')
    readme = f"""# TS2RUST conversion-quality report — lane `experimental-b`

## Verdict

**Status: complete-with-gaps.** The deterministic pipeline runs end-to-end at rewrite baseline `{git_head(REWRITE)[:10]}` and is useful as a file/statement inventory, but it is **not yet strong enough to serve as the sole deterministic conversion contract** for this lane. Extraction covers 100% of the 509 assigned code files, yet only {aggregate['assigned_package_src_coverage_pct']}% of the 734 TypeScript/JS files present under the assigned packages' `src/` trees are in the lane bundle, and the skeletons omit or actively distort several high-impact constructs.

Command run from `/Users/devin/repos/deepseek-harness-gpui`:

```sh
{COMMAND}
```

Observed output:

```text
wrote /tmp/ts2rust-validation-experimental-b/ts2rust-ir.json: 509 files
wrote /tmp/ts2rust-validation-experimental-b: 739 interfaces, 0 enums, 410 aliases, 1461 functions, 214 jsx roots
wrote /tmp/ts2rust-validation-experimental-b: 509 source files
```

## Exact coverage summary

| Metric | Count / percentage |
|---|---:|
| Packages / target scopes | {len(lane['packages'])} / {len({p['target_scope'] for p in lane['packages']})} |
| Assigned file entries | {len(assigned_entries)} |
| Assigned code files (`.ts/.tsx/.js/.mjs`) | {len(assigned_code)} |
| Assigned non-code files excluded | {len(assigned_noncode)} (8 CSS modules; {pct(len(assigned_noncode), len(assigned_entries))}% of all assigned entries) |
| Manifest / IR / skeleton source entries | {len(manifest_files)} / {len(ir['files'])} / {len(index['sources'])} |
| Extraction coverage of assigned code files | {pct(len(manifest_files), len(assigned_code))}% |
| Physical source lines / bytes examined | {aggregate['source_lines_physical']:,} / {aggregate['source_bytes']:,} |
| Package `src` code files vs assigned | {len(assigned_src_code)} / {len(all_package_src)} ({aggregate['assigned_package_src_coverage_pct']}%) |
| Relative imports into existing files outside bundle | {aggregate['dependencies']['relative_existing_outside_lane']} imports to {len(outside_counter)} files |
| Bare module imports / distinct modules | {aggregate['dependencies']['bare_imports']} / {len(bare_counter)} |
| Parse diagnostics under extractor heuristic | {aggregate['parse_diagnostics']['total_parse_diagnostics']} in {aggregate['parse_diagnostics']['files_with_parse_diagnostics']} files |

The eight assigned-but-excluded files are CSS modules; see `conversion-quality.json` for exact paths. No relative import was unresolved, but the bundle does not close over 140 existing local dependency files.

## Extraction fidelity

| Construct | Oracle AST count | Extracted/rendered | Coverage / gap |
|---|---:|---:|---|
| Interfaces | {ast_agg['interfaces']} | {ir_kind_counts['InterfaceDeclaration']} IR / {len(re.findall(r'^pub struct ', types_text, re.M))} structs | {pct(ir_kind_counts['InterfaceDeclaration'], ast_agg['interfaces'])}% of all interfaces; {ast_agg['interfaces'] - ir_kind_counts['InterfaceDeclaration']} nested/module-augmented interfaces not structural |
| Type aliases | {ast_agg['typeAliases']} | {ir_kind_counts['TypeAliasDeclaration']} IR / {len(re.findall(r'^pub type ', types_text, re.M))} type aliases + {len(re.findall(r'^pub enum ', types_text, re.M))} literal-union enums | {pct(ir_kind_counts['TypeAliasDeclaration'], ast_agg['typeAliases'])}% extraction; rendering is lossy |
| Classes | {ast_agg['classes']} | {class_count} IR / **0 skeleton blocks** | 0% skeleton rendering; {sum(class_member_counts.values())} members omitted |
| Top-level function declarations | {ast_agg['topFunctionDeclarations']} | {ir_kind_counts['FunctionDeclaration']} IR / {len(re.findall(r'^pub (?:async )?fn ', functions_text, re.M))} rendered | 100% signature inventory, all bodies `todo!` |
| All function declarations incl. nested | {ast_agg['functionDeclarations']} | {ir_kind_counts['FunctionDeclaration']} independently extracted | {pct(ir_kind_counts['FunctionDeclaration'], ast_agg['functionDeclarations'])}%; nested bodies remain only inside containing text |
| Arrow functions / function expressions | {ast_agg['arrowFunctions']} / {ast_agg['functionExpressions']} | 0 independently rendered | not conversion units; {ast_agg['topVariableFunctionInitializers']} top-level variable initializers omitted |
| Methods / constructors | {ast_agg['methodDeclarations']} / {ast_agg['constructors']} | 0 rendered as methods | no class/object method skeletons |
| JSX outermost roots | {ast_agg['jsxRootCount']} | {sum(len(f['jsxRoots']) for f in ir['files'])} | 100% roots, but only {jsx_serialized_elements}/{jsx_ast_nodes} element/fragment nodes serialized ({pct(jsx_serialized_elements, jsx_ast_nodes)}%) |

## Highest-impact objective gaps

`unhandled-constructs.json` ranks {len(unhandled)} gaps: {critical} critical, {high} high, {medium} medium, {low} low. The critical findings are:

1. **Type erasure/corruption**: {len(utility_erased_aliases)} aliases erase utility types such as `Branded`, `Pick`, `Partial`, `Extract`; {len(long_generated_alias_rhs)} generated alias right-hand sides exceed 100 characters because object unions/comments are concatenated into meaningless identifiers. Example: `ForgeLensId = Branded<'ForgeLensId'>` at `packages/experimental/client-ui-forge/src/types.ts:461` renders as `pub type ForgeLensId = Branded;`.
2. **Dependency closure absent**: {aggregate['dependencies']['relative_existing_outside_lane']} relative imports ({pct(aggregate['dependencies']['relative_existing_outside_lane'], imports_total)}% of all imports) resolve to existing source files outside the bundle, including same-package files such as `packages/experimental/claude-code-mods/src/types.ts`.
3. **Classes absent**: {class_count} classes, {sum(class_member_counts.values())} class members, {ast_agg['nonPublicClassMembers']} non-public methods and {ast_agg['constructors']} constructors are captured only as raw IR text with no generated conversion checklist.
4. **Generator/stream semantics obscured**: {ast_agg['generatorFunctions']} generator functions ({ast_agg['asyncGeneratorFunctions']} async) and {ast_agg['yieldExpressions']} yield expressions exist, but extractor/skeleton records only an `async` boolean.
5. **UI evidence incomplete**: all 8 assigned CSS modules are excluded; JSX expressions hide {jsx_ast_nodes - jsx_serialized_elements} element/fragment nodes ({pct(jsx_ast_nodes - jsx_serialized_elements, jsx_ast_nodes)}%).

## Semantic risk summary

See `semantic-conversion-risks.md` for exact source citations. Headline scan counts across the 509 extracted files:

- zod runtime schemas: {semantic['zod_runtime_schemas']['matches']} `z.object` matches in {semantic['zod_runtime_schemas']['files']} files.
- process/wire boundaries: {semantic['process_wire_boundaries']['matches']} matches in {semantic['process_wire_boundaries']['files']} files.
- lifecycle/disposal: {semantic['class_lifecycle_disposal']['matches']} matches in {semantic['class_lifecycle_disposal']['files']} files.
- error typing: {semantic['error_typing']['matches']} matches in {semantic['error_typing']['files']} files.
- branded/opaque types: {semantic['branded_or_opaque_types']['matches']} matches in {semantic['branded_or_opaque_types']['files']} files.
- persistence/schema evidence: {semantic['persistence_formats']['matches']} matches in {semantic['persistence_formats']['files']} files.

## Oracle evidence

The lane packages contain {len(all_tests)} test files, {len(all_fixtures)} fixture files and {len(all_support)} other TypeScript test-support files (excluding `node_modules`, `lib` and build outputs). {sum(1 for row in rows if row['test_files'] == 0)} packages have zero test files. `oracle-fixture-plan.json` gives compact per-package selections and high-confidence snapshot directories; it intentionally does not duplicate large fixture content.

## Artifact guide

- `conversion-quality.json` — aggregate and per-package machine-readable metrics.
- `crate-unit-coverage.csv` — one row per package/target scope.
- `unhandled-constructs.json` — severity-ranked extractor/skeleton gaps with exact evidence.
- `semantic-conversion-risks.md` — semantic risk register tied to source paths/lines.
- `oracle-fixture-plan.json` — reusable oracle/fixture plan.
- `ast_probe.mjs` and `analyze_conversion.py` — reproducible validation scripts used for these artifacts.

No production scopes, crate manifests, lane ownership files, original TypeScript files, or `rust/tools` files were modified.
"""
    (ARTIFACT_DIR / 'README.md').write_text(readme, encoding='utf-8')

    structured = {
        'lane': LANE,
        'status': 'complete-with-gaps',
        'summary': f"Pipeline ran successfully for 509/509 assigned code files, but extraction excludes 8 assigned CSS modules, leaves 324 relative imports to 140 existing files outside the bundle, renders no classes, drops 304 interface members, erases/corrupts complex TypeScript types, and requires explicit semantic validation for streams, lifecycle, serde/zod, UI assets and process boundaries.",
        'artifacts': [
            str(ARTIFACT_DIR / 'README.md'),
            str(ARTIFACT_DIR / 'conversion-quality.json'),
            str(ARTIFACT_DIR / 'crate-unit-coverage.csv'),
            str(ARTIFACT_DIR / 'unhandled-constructs.json'),
            str(ARTIFACT_DIR / 'semantic-conversion-risks.md'),
            str(ARTIFACT_DIR / 'oracle-fixture-plan.json'),
            str(ARTIFACT_DIR / 'structured-output.json'),
        ],
        'critical_findings': f"Critical: utility/tagged types are corrupted (64 utility-erased aliases; 45 long concatenated RHS); dependency closure missing (324 imports to 140 outside files); 118 classes/1215 members absent from skeletons; generator/stream semantics obscured; CSS/UI evidence incomplete. See unhandled-constructs.json.",
    }
    (ARTIFACT_DIR / 'structured-output.json').write_text(json.dumps(structured, indent=2) + '\n', encoding='utf-8')
    print(json.dumps({'status': structured['status'], 'artifactDir': str(ARTIFACT_DIR), 'rows': len(rows), 'unhandledItems': len(unhandled)}, indent=2))


if __name__ == '__main__':
    main()
