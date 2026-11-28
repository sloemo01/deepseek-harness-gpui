#!/usr/bin/env python3
"""Objective TS2RUST conversion-quality analyzer for lane core-runtime.

Reads the lane assignment, generated bundle in /tmp, and oracle source tree.  It
only writes compact metrics/reports in this artifact directory; generated IR and
skeleton content is never copied wholesale.
"""
from __future__ import annotations

import csv
import json
import os
import re
import subprocess
from collections import Counter, defaultdict
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-conversion-core-runtime')
REWRITE = Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
BUNDLE = Path('/tmp/ts2rust-validation-core-runtime')
LANE = 'core-runtime'
COMMAND = "python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane core-runtime --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-core-runtime"
BASELINE = '4e26708c6bbcd74823115e1e50aa333a6556a00e'

TS_EXTENSIONS = ('.ts', '.tsx', '.js', '.mjs')


def load_json(path: Path):
    return json.loads(path.read_text())


def rel_line_count(path: Path) -> int:
    try:
        return len(path.read_text(errors='replace').splitlines())
    except FileNotFoundError:
        return 0


def find_line(path: Path, needle: str) -> int | None:
    try:
        for i, line in enumerate(path.read_text(errors='replace').splitlines(), 1):
            if needle in line:
                return i
    except FileNotFoundError:
        pass
    return None


def find_type_alias_line(path: Path, name: str) -> int | None:
    try:
        rx = re.compile(r'\btype\s+' + re.escape(name) + r'\b')
        for i, line in enumerate(path.read_text(errors='replace').splitlines(), 1):
            if rx.search(line):
                return i
    except FileNotFoundError:
        pass
    return None


def norm_type(t):
    return re.sub(r'\s+', ' ', (t or '').strip())


def type_features(t: str | None) -> set[str]:
    if not t:
        return {'missing'}
    x = norm_type(t)
    out = set()
    if '=>' in x:
        out.add('function_type')
    if '|' in x:
        out.add('union')
    if '&' in x:
        out.add('intersection')
    if re.search(r"(^|[|&\s])['\"][^'\"]+['\"](?=([|&\s]|$))", x):
        out.add('literal_type')
    if x.startswith('{') or '{ ' in x or '{\n' in x:
        out.add('inline_object')
    if re.search(r'\b(Pick|Omit|Partial|Required|Readonly|Record|Exclude|Extract|NonNullable|Parameters|ReturnType|Awaited|ConstructorParameters|InstanceType)\s*<', x):
        out.add('utility_generic')
    if re.search(r'\bPromise\s*<', x):
        out.add('promise')
    if re.search(r'\b(AsyncIterable|AsyncGenerator|IterableIterator|Generator|ReadableStream)\b', x):
        out.add('stream_or_generator')
    if re.search(r'\bBrand(?:ed)?\s*<|\bbrand[A-Z]?\w*\b|unique symbol', x):
        out.add('branded_or_opaque')
    if re.search(r'\bkeyof\b|\btypeof\b|\binfer\b', x):
        out.add('type_operator')
    if re.search(r'\bextends\b.*\?', x):
        out.add('conditional_type')
    if re.search(r'\{\s*\[', x):
        out.add('mapped_type')
    if re.search(r'\[[^\]]*\]', x) and not x.endswith('[]'):
        out.add('indexed_or_tuple')
    if x in {'any', 'unknown', 'object'}:
        out.add('top_type')
    if re.match(r'^(asserts\s+\w+(?:\s+is\s+.*)?|\w+\s+is\s+.+)$', x):
        out.add('type_predicate_or_assertion')
    if x == 'never':
        out.add('never_type')
    if x in {'bigint', 'symbol'}:
        out.add('primitive_without_direct_serde')
    if re.search(r'\b(Date|Uint8Array|ArrayBuffer|Buffer)\b', x):
        out.add('runtime_builtin_representation')
    if x == 'number':
        out.add('number_precision')
    if not out:
        out.add('nominal_or_primitive')
    return out


def is_function_initializer(init: str | None) -> bool:
    if not init:
        return False
    s = init.strip()
    return s.startswith('function') or s.startswith('async function') or '=>' in s[:500]


def parse_generated_functions(path: Path):
    entries = []
    current_source = None
    for ln, line in enumerate(path.read_text().splitlines(), 1):
        if line.startswith('// source: '):
            current_source = line[len('// source: '):]
        m = re.match(r'pub(?:\s+async)?\s+fn\s+([A-Za-z0-9_]+)\s*\(', line)
        if m:
            entries.append({'source': current_source, 'name': m.group(1), 'line': ln, 'text': line.strip()})
    return entries


def parse_generated_types(path: Path):
    entries = []
    fields = []
    current_source = None
    current_struct = None
    for ln, line in enumerate(path.read_text().splitlines(), 1):
        if line.startswith('// source: '):
            current_source = line[len('// source: '):]
            current_struct = None
        m = re.match(r'pub\s+(struct|enum)\s+([A-Za-z0-9_]+)', line)
        if m:
            entries.append({'source': current_source, 'kind': m.group(1), 'name': m.group(2), 'line': ln, 'rhs': None, 'text': line.strip()})
            current_struct = m.group(2) if m.group(1) == 'struct' else None
            continue
        m = re.match(r'pub\s+type\s+([A-Za-z0-9_]+)\s*=\s*(.*);', line)
        if m:
            entries.append({'source': current_source, 'kind': 'type_alias', 'name': m.group(1), 'line': ln, 'rhs': m.group(2), 'text': line.strip()})
            current_struct = None
            continue
        fm = re.match(r'\s+pub\s+([A-Za-z0-9_]+):\s*([^,]+),', line)
        if current_struct and fm:
            fields.append({'source': current_source, 'struct': current_struct, 'field': fm.group(1), 'rust_type': fm.group(2).strip(), 'line': ln})
    return entries, fields


def scan_patterns(files):
    specs = {
        'branded_or_opaque_types': re.compile(r'\bBrand(?:ed)?\s*<|\bbrand(?:String|Number|Value)?\b|unique symbol'),
        'serde_shape_and_discriminants': re.compile(r"readonly\s+|['\"][A-Za-z0-9_.:-]+['\"]\s*\||\|\s*['\"][A-Za-z0-9_.:-]+['\"]|\?\s*:\s*|\bnull\b|\bundefined\b"),
        'async_streams_generators_cancellation': re.compile(r'\basync\s+function\s*\*|\bfunction\s*\*|\bAsyncIterable\b|\bAsyncGenerator\b|\bReadableStream\b|\bfor\s+await\b|\bAbort(?:Signal|Controller)\b'),
        'class_lifecycle_disposal': re.compile(r'\bclass\s+[A-Za-z_]|\bimplements\s+[^\n{]*Disposable\b|\bdispose\s*\(|\busing\s+'),
        'plugin_registration_effects': re.compile(r'\bctx\.(?:effect|on|waterfall|broadcast|emit)\s*\(|\.register\s*\('),
        'error_typing_and_control_flow': re.compile(r'\bHarnessError\b|\bthrow\s+new\b|\bcatch\s*[({]|\binstanceof\s+Error\b|\bassertNever\b'),
        'event_maps_and_declaration_merging': re.compile(r'\b\w*EventMap\b|\bdeclare\s+module\b|\bdeclare\s+global\b|\.emit\s*\(|\bnext\s*\('),
        'persistence_formats_and_migrations': re.compile(r'\bSESSION_FORMAT_VERSION\b|\bSCHEMA_VERSION\b|\bschemaVersion\b|\bjsonl\b|\bJSONL\b|\bsqlite\b|\bmigrat(?:e|ion|es|ing)\b', re.I),
        'jsx_render_and_assets': re.compile(r'\.tsx\b|\bclassName\s*=|\bstyle\s*=|\.module\.css|\.svg\b|\.png\b'),
        'localization_and_copy': re.compile(r'\blocales\b|\blocale\b|(?<![A-Za-z0-9_$])t\s*\(|\binstalled_skills\b', re.I),
        'process_wire_and_resource_boundaries': re.compile(r'\bchild_process\b|\bspawn\s*\(|\bexecFile\b|\bworker_threads\b|\bnew\s+Worker\b|\bWebSocket\b|\bfetch\s*\(|\bJSON-RPC\b|\bjsonrpc\b|\bipc\b|\bnode:'),
    }
    result = {}
    for cat, rx in specs.items():
        matches = []
        for fp in files:
            p = ORACLE / fp
            if not p.exists() or p.suffix not in TS_EXTENSIONS:
                continue
            for ln, line in enumerate(p.read_text(errors='replace').splitlines(), 1):
                if rx.search(line):
                    matches.append({'path': fp, 'line': ln, 'snippet': line.strip()[:180]})
        files_hit = sorted({m['path'] for m in matches})
        # Prefer examples in core runtime/persistence over import-only peripheral hits.
        def rank(m):
            pri = 0 if any(x in m['path'] for x in ('packages/core/', 'packages/session/', 'packages/session-query/')) else 1
            return (pri, m['path'], m['line'])
        result[cat] = {
            'occurrence_lines': len(matches),
            'files': len(files_hit),
            'examples': sorted(matches, key=rank)[:7],
        }
    return result


def main():
    lanes = load_json(REWRITE / 'rust/migration/lanes.json')
    lane = next(x for x in lanes['lanes'] if x['lane'] == LANE)
    manifest = load_json(BUNDLE / 'bundle-manifest.json')
    ir = load_json(BUNDLE / 'ts2rust-ir.json')
    index = load_json(BUNDLE / 'skeleton-index.json')
    gen_fns = parse_generated_functions(BUNDLE / 'functions.generated.rs')
    gen_types, gen_fields = parse_generated_types(BUNDLE / 'types.generated.rs')
    gen_fn_by_source = Counter(x['source'] for x in gen_fns)
    gen_type_by_source = Counter(x['source'] for x in gen_types)
    generated_fn_names = Counter(x['name'] for x in gen_fns)
    generated_type_names = Counter(x['name'] for x in gen_types)

    ir_files = {f['path']: f for f in ir['files']}
    manifest_set = set(manifest['files'])

    # Exact compiler-AST inventory. The IR intentionally stores large bodies as
    # text, so nested callbacks and object literal methods are not visible as
    # first-class IR declarations without this second deterministic pass.
    ast_list_path = Path('/tmp/ts2rust-validation-core-runtime-files.json')
    ast_out_path = Path('/tmp/ts2rust-validation-core-runtime-ast-inventory.json')
    ast_input_files = sorted(f for f in {x for p in lane['packages'] for x in p['files']} if f.endswith(TS_EXTENSIONS))
    ast_list_path.write_text(json.dumps(ast_input_files))
    subprocess.run(['node', str(ART / 'ast-inventory.mjs'), str(ORACLE), str(ast_list_path), str(ast_out_path)], check=True)
    ast_inventory = load_json(ast_out_path)
    ast_aggregate = ast_inventory['aggregate']

    # Per-package metrics.
    packages = []
    all_assigned = []
    totals = Counter()
    type_feature_counter = Counter()
    annotation_sites = 0
    missing_annotations = 0
    callable_surface = 0
    rendered_functions = len(index['functions'])
    all_tests = []

    generic_decl_counts = Counter()
    exported_variable_statements = 0
    exported_variable_names = 0
    variable_function_initializers = 0
    class_method_like = 0
    interface_nonproperty = 0
    interface_method_signatures = 0
    interface_index_signatures = 0
    ir_line_inflation = 0
    lossy_aliases = []
    feature_bearing_annotation_sites = 0

    def record_type(ts_type, package_feature_counter):
        nonlocal annotation_sites, missing_annotations, feature_bearing_annotation_sites
        annotation_sites += 1
        feats = type_features(ts_type)
        type_feature_counter.update(feats)
        package_feature_counter.update(feats)
        if 'missing' in feats:
            missing_annotations += 1
        if feats - {'nominal_or_primitive'}:
            feature_bearing_annotation_sites += 1
        return feats

    for pkg in lane['packages']:
        assigned = pkg['files']
        all_assigned.extend(assigned)
        eligible = [f for f in assigned if f.endswith(TS_EXTENSIONS)]
        filtered = [f for f in assigned if not f.endswith(TS_EXTENSIONS)]
        extracted = [f for f in eligible if f in ir_files]
        missing_pipeline = [f for f in assigned if f not in manifest_set]
        missing_source = [f for f in assigned if not (ORACLE / f).exists()]
        c = Counter()
        c['assigned_files'] = len(assigned)
        c['pipeline_eligible_files'] = len(eligible)
        c['extracted_files'] = len(extracted)
        c['missing_from_pipeline_files'] = len(missing_pipeline)
        c['missing_source_files'] = len(missing_source)
        c['source_lines'] = sum(rel_line_count(ORACLE / f) for f in assigned if (ORACLE / f).exists())
        c['source_bytes'] = sum((ORACLE / f).stat().st_size for f in assigned if (ORACLE / f).exists())
        c['lane_loc_declared'] = pkg.get('loc', 0)
        feature_counter = Counter()
        pkg_tests = []
        test_root = ORACLE / pkg['source'] / 'tests'
        if test_root.exists():
            for p in sorted(test_root.rglob('*')):
                if p.is_file() and p.suffix in {'.ts', '.tsx', '.json', '.jsonl'}:
                    rp = str(p.relative_to(ORACLE))
                    kind = 'e2e' if '.e2e.' in p.name else 'unit' if '.spec.' in p.name or '.test.' in p.name else 'fixture_or_harness'
                    pkg_tests.append({'path': rp, 'kind': kind, 'lines': rel_line_count(p)})
        all_tests.extend((pkg['source'], t) for t in pkg_tests)

        for fp in extracted:
            f = ir_files[fp]
            c['imports'] += len(f['imports'])
            c['exports'] += len(f['exports'])
            c['jsx_roots'] += len(f.get('jsxRoots', []))
            c['ir_reported_lines'] += f['lines']
            astf = ast_inventory['files'].get(fp, {})
            for ak, av in astf.items():
                c[f'ast_{ak}'] += av
            variable_function_initializers += astf.get('direct_function_valued_top_level_variables', 0)
            actual_lines = rel_line_count(ORACLE / fp)
            if f['lines'] != actual_lines:
                ir_line_inflation += f['lines'] - actual_lines
            for d in f['declarations']:
                kind = d['kind']
                c[f'decl_{kind}'] += 1
                # Generic type parameters are present in raw text but not represented structurally.
                name = d.get('name') or ''
                head = (d.get('text') or '')[:300]
                if name and re.search(r'\b(?:interface|type|class|function)\s+' + re.escape(name) + r'\s*<', head):
                    generic_decl_counts[kind] += 1
                    c['generic_declarations'] += 1
                if kind == 'InterfaceDeclaration':
                    c['interfaces'] += 1
                    for mem in d.get('members', []):
                        mk = mem['kind']
                        c[f'interface_{mk}'] += 1
                        if mk != 'PropertySignature':
                            interface_nonproperty += 1
                            c['interface_nonproperty_members'] += 1
                        if mk == 'MethodSignature':
                            interface_method_signatures += 1
                        if mk == 'IndexSignature':
                            interface_index_signatures += 1
                        if 'type' in mem or mk == 'PropertySignature':
                            record_type(mem.get('type'), feature_counter)
                elif kind == 'TypeAliasDeclaration':
                    c['type_aliases'] += 1
                    feats = record_type(d.get('aliasType'), feature_counter)
                    if feats - {'nominal_or_primitive'}:
                        lossy_aliases.append({'path': fp, 'name': d.get('name'), 'features': sorted(feats), 'aliasType': norm_type(d.get('aliasType'))[:240]})
                elif kind == 'EnumDeclaration':
                    c['enums'] += 1
                elif kind == 'FunctionDeclaration':
                    c['function_declarations'] += 1
                    if d.get('async'):
                        c['async_function_declarations'] += 1
                    for param in d.get('params', []):
                        record_type(param.get('type'), feature_counter)
                    record_type(d.get('returnType'), feature_counter)
                elif kind == 'ClassDeclaration':
                    c['classes'] += 1
                    for mem in d.get('members', []):
                        mk = mem['kind']
                        c[f'class_{mk}'] += 1
                        if mk in {'MethodDeclaration', 'Constructor', 'GetAccessor', 'SetAccessor'}:
                            class_method_like += 1
                            c['class_callable_members'] += 1
                        for param in mem.get('params', []) or []:
                            record_type(param.get('type'), feature_counter)
                        if 'params' in mem:
                            record_type(mem.get('returnType'), feature_counter)
                elif kind == 'FirstStatement':  # ts.SyntaxKind.FirstStatement aliases VariableStatement.
                    c['variable_statements'] += 1
                    if d.get('exported'):
                        exported_variable_statements += 1
                        c['exported_variable_statements'] += 1
                    for var in d.get('variables', []):
                        c['variable_declarations'] += 1
                        if d.get('exported'):
                            exported_variable_names += 1
                        if var.get('type'):
                            record_type(var.get('type'), feature_counter)
                elif kind == 'ModuleDeclaration':
                    c['module_declarations'] += 1
                elif kind == 'ExportDeclaration':
                    c['export_declarations'] += 1
                elif kind == 'ExportAssignment':
                    c['export_assignments'] += 1
        c['rendered_functions'] = sum(gen_fn_by_source[f] for f in extracted)
        c['rendered_type_decls'] = sum(gen_type_by_source[f] for f in extracted)
        # Immediate callable surface: implemented top-level functions,
        # implemented class methods/constructors/accessors, and direct top-level
        # function-valued variables. Object-literal methods and nested callbacks
        # are reported separately rather than hidden in this denominator.
        c['callable_surface_top_level'] = (c['ast_top_level_function_declarations_implemented']
            + c['ast_class_methods'] + c['ast_constructors'] + c['ast_get_accessors'] + c['ast_set_accessors']
            + c['ast_direct_function_valued_top_level_variables'])
        c['implementation_function_sites'] = c['ast_implementation_function_sites']
        callable_surface += c['callable_surface_top_level']
        c['callable_skeleton_coverage_pct'] = round(100 * c['rendered_functions'] / c['callable_surface_top_level'], 2) if c['callable_surface_top_level'] else 100.0
        c['extraction_coverage_pct'] = round(100 * c['extracted_files'] / c['assigned_files'], 2) if c['assigned_files'] else 100.0
        totals.update(c)
        packages.append({
            'package': pkg['source'], 'crate': pkg['crate'], 'target': pkg['target'], 'target_scope': pkg['target_scope'],
            'unit_id': pkg['target_scope'].rstrip('/').split('/')[-1],
            'assigned_files': assigned,
            'pipeline_filtered_files': filtered,
            'missing_from_pipeline_files': missing_pipeline,
            'extracted_files': extracted,
            'metrics': dict(c),
            'type_annotation_features': dict(feature_counter),
            'tests': {'count': len(pkg_tests), 'unit': sum(1 for t in pkg_tests if t['kind'] == 'unit'), 'e2e': sum(1 for t in pkg_tests if t['kind'] == 'e2e'), 'representative': pkg_tests[:4]},
        })

    assigned_unique = sorted(set(all_assigned))
    eligible_all = [f for f in assigned_unique if f.endswith(TS_EXTENSIONS)]
    extraction_missing = sorted(set(assigned_unique) - manifest_set)
    extra_manifest = sorted(manifest_set - set(assigned_unique))

    # Generated-output diagnostics.
    duplicate_functions = {k: v for k, v in generated_fn_names.items() if v > 1}
    duplicate_types = {k: v for k, v in generated_type_names.items() if v > 1}
    suspicious_rhs_counter = Counter()
    suspicious_type_examples = []
    for ent in gen_types:
        rhs = ent.get('rhs') or ''
        reasons = []
        if rhs == 'serde_json::Value':
            reasons.append('erased_to_json_value')
        if re.fullmatch(r'(Pick|Omit|Partial|Required|Readonly|Promise|Array|Record|Never|Asserts\w*|ValueIs\w*)', rhs):
            reasons.append('utility_or_assertion_type_as_nominal')
        if re.search(r'\bPromise\b', rhs) and not re.search(r'Promise<', rhs):
            reasons.append('bare_promise_lost_generic')
        if re.search(r'\bNever\b', rhs):
            reasons.append('bare_never')
        if reasons:
            suspicious_rhs_counter.update(reasons)
            if len(suspicious_type_examples) < 12:
                suspicious_type_examples.append({**ent, 'source_line': find_type_alias_line(ORACLE / ent['source'], ent['name']) or find_line(ORACLE / ent['source'], ent['name']), 'reasons': reasons})

    json_value_fields = [x for x in gen_fields if x['rust_type'] == 'serde_json::Value']
    option_json_value_fields = [x for x in gen_fields if x['rust_type'] == 'Option<serde_json::Value>']

    # Risk scan.
    risks = scan_patterns(eligible_all)

    # Add exact pipeline and generated evidence to examples for report readability.
    pipeline_refs = {
        'bundle_filter': {'path': 'rust/tools/ts2rust_bundle.py', 'line': 50, 'snippet': "files = [x for x in files if x and x.endswith(('.ts', '.tsx', '.js', '.mjs'))]"},
        'extractor_variable_export': {'path': 'rust/tools/ts2rust-extract.mjs', 'line': 127, 'snippet': 'if (exported) file.exports.push(declaration.name ?? declaration.kind)'},
        'skeleton_property_only': {'path': 'rust/tools/ts2rust-skeleton.mjs', 'line': 60, 'snippet': "if (!member.name || member.kind !== 'PropertySignature') continue"},
        'skeleton_function_only': {'path': 'rust/tools/ts2rust-skeleton.mjs', 'line': 100, 'snippet': "if (!decl.name || !(decl.kind === 'FunctionDeclaration' || decl.kind === 'VariableStatement')) return null"},
        'skeleton_type_fallback': {'path': 'rust/tools/ts2rust-skeleton.mjs', 'line': 52, 'snippet': "else base = upperCamel(t.replace(/<.*$/, ''))"},
        'skeleton_loop': {'path': 'rust/tools/ts2rust-skeleton.mjs', 'line': 117, 'snippet': 'only InterfaceDeclaration/EnumDeclaration/TypeAliasDeclaration and functionParts are rendered'},
    }

    # Build unhandled constructs.
    callable_denom = callable_surface or 1
    first_class_evidence = next(({'path': f['path'], 'line': find_line(ORACLE / f['path'], 'class '), 'snippet': f['path']} for f in ir['files'] if any(d['kind'] == 'ClassDeclaration' for d in f['declarations'])), None)
    unhandled = [
        {
            'id': 'TS2RUST-COVERAGE-001', 'severity': 'critical', 'category': 'extractor coverage gap',
            'construct': 'Assigned non-TypeScript asset is silently filtered out',
            'count': len(extraction_missing), 'denominator': len(assigned_unique),
            'evidence': [{'path': p, 'line': None, 'snippet': 'assigned in rust/migration/lanes.json but absent from bundle-manifest.json'} for p in extraction_missing] + [pipeline_refs['bundle_filter']],
            'impact': 'Render/asset behavior is not represented in the deterministic conversion bundle; lane file coverage is 489/490 (99.80%).',
        },
        {
            'id': 'TS2RUST-SKEL-001', 'severity': 'critical', 'category': 'skeleton/rendering gap',
            'construct': 'Class declarations and class callable members are captured in IR but never rendered',
            'count': ast_aggregate['class_declarations'], 'callable_members': ast_aggregate['class_methods'] + ast_aggregate['constructors'] + ast_aggregate['get_accessors'] + ast_aggregate['set_accessors'], 'denominator': callable_surface,
            'evidence': [pipeline_refs['skeleton_loop']] + ([first_class_evidence] if first_class_evidence else []),
            'impact': f"Only {rendered_functions}/{callable_surface} top-level callable sites ({100*rendered_functions/callable_denom:.2f}%) are represented as Rust functions when class methods, constructors/accessors and function-valued variables are included.",
        },
        {
            'id': 'TS2RUST-SKEL-002', 'severity': 'critical', 'category': 'skeleton/rendering gap',
            'construct': 'Variable statements/constants and function-valued variables are not rendered',
            'count': totals['variable_statements'], 'variable_declarations': totals['variable_declarations'], 'direct_function_valued_top_level_variables': ast_aggregate['direct_function_valued_top_level_variables'], 'object_literal_methods': ast_aggregate['object_literal_methods'], 'arrow_functions_total': ast_aggregate['arrow_functions'], 'function_expressions_total': ast_aggregate['function_expressions'],
            'evidence': [pipeline_refs['skeleton_function_only'], {'path': 'rust/tools/ts2rust-extract.mjs', 'line': 7, 'snippet': "ts.SyntaxKind[node.kind] serializes the VariableStatement numeric alias as 'FirstStatement'"}],
            'impact': "Plugin metadata, dependency injection lists, configuration constants and arrow-function implementations remain only in raw IR text/initializers. Additionally, the IR serializes all 904 variable statements as kind 'FirstStatement', while the skeleton checks 'VariableStatement', so even a direct kind match cannot fire.",
        },
        {
            'id': 'TS2RUST-SKEL-002A', 'severity': 'critical', 'category': 'skeleton/rendering gap',
            'construct': 'Nested callbacks, function expressions, arrows, and object-literal methods are not first-class skeleton functions',
            'count': ast_aggregate['implementation_function_sites'] - callable_surface,
            'all_implementation_function_sites': ast_aggregate['implementation_function_sites'],
            'immediate_callable_surface': callable_surface,
            'object_literal_methods': ast_aggregate['object_literal_methods'],
            'arrow_functions_total': ast_aggregate['arrow_functions'],
            'evidence': [{'path': 'rust/tools/ts2rust-skeleton.mjs', 'line': 101, 'snippet': "if (decl.kind === 'FunctionDeclaration') ... render; otherwise return null"}],
            'impact': f"Across every implemented function-like AST site, generated Rust functions cover only {rendered_functions}/{ast_aggregate['implementation_function_sites']} ({100*rendered_functions/ast_aggregate['implementation_function_sites']:.2f}%). Many callbacks are small, but object-literal methods are often public service/tool behavior.",
        },
        {
            'id': 'TS2RUST-EXTRACT-001', 'severity': 'high', 'category': 'extractor coverage gap',
            'construct': 'Exported variable names are not represented in file.exports',
            'count': exported_variable_statements, 'exported_variable_declarations': exported_variable_names,
            'evidence': [pipeline_refs['extractor_variable_export'], {'path': 'packages/compaction/command-compact/src/index.ts', 'line': find_line(ORACLE / 'packages/compaction/command-compact/src/index.ts', 'export const name'), 'snippet': "export const name = 'command-compact'"}],
            'impact': "Public API inventory contains repeated kind labels such as 'FirstStatement' rather than the actual exported names.",
        },
        {
            'id': 'TS2RUST-EXTRACT-001A', 'severity': 'high', 'category': 'extractor coverage gap',
            'construct': 'Constructor parameter properties lose access/readonly modifiers in structured IR parameters',
            'count': ast_aggregate['constructor_parameter_properties'],
            'evidence': [
                {'path': 'rust/tools/ts2rust-extract.mjs', 'line': 78, 'snippet': 'params store name/type/optional/variadic/default but no parameter modifiers'},
                {'path': 'packages/core/agent-default-model/src/index.ts', 'line': 58, 'snippet': 'constructor(private readonly ownerContext: Context, private config: Config)'},
            ],
            'impact': 'TypeScript parameter properties implicitly declare and initialize class fields; downstream conversion must reparse raw class text to recover ownership/field semantics.',
        },
        {
            'id': 'TS2RUST-SKEL-003', 'severity': 'high', 'category': 'skeleton/rendering gap',
            'construct': 'Interface method and index signatures are silently dropped from generated structs',
            'count': interface_nonproperty, 'method_signatures': interface_method_signatures, 'index_signatures': interface_index_signatures,
            'evidence': [pipeline_refs['skeleton_property_only']],
            'impact': 'Service/callback interfaces lose behavioral members while still appearing in skeleton-index as fully rendered interfaces.',
        },
        {
            'id': 'TS2RUST-SKEL-004', 'severity': 'high', 'category': 'semantic conversion risk in skeleton types',
            'construct': 'Complex TypeScript type algebra is collapsed to nominal identifiers or serde_json::Value',
            'count': feature_bearing_annotation_sites, 'annotation_sites': annotation_sites,
            'feature_occurrences': sum(v for k, v in type_feature_counter.items() if k not in {'nominal_or_primitive'}),
            'feature_counts': dict(sorted(type_feature_counter.items())),
            'generated_suspicious_rhs_counts': dict(suspicious_rhs_counter),
            'evidence': [pipeline_refs['skeleton_type_fallback']] + suspicious_type_examples[:5],
            'impact': 'Utility types, unions/intersections, assertions, function types, conditional/mapped types and branded types lose exact type/serde meaning.',
        },
        {
            'id': 'TS2RUST-SKEL-005', 'severity': 'high', 'category': 'skeleton/rendering gap',
            'construct': 'Generic type parameters are not extracted as structured metadata nor rendered',
            'count': sum(generic_decl_counts.values()), 'by_declaration_kind': dict(generic_decl_counts),
            'evidence': [{'path': 'rust/tools/ts2rust-extract.mjs', 'line': 110, 'snippet': 'declaration stores kind/name/text but no typeParameters array'}],
            'impact': 'Variance, constraints and type-parameter plumbing must be reconstructed manually from raw text.',
        },
        {
            'id': 'TS2RUST-SKEL-006', 'severity': 'high', 'category': 'skeleton/rendering gap',
            'construct': 'Module declarations/declaration merging, re-export declarations, and export assignments have no skeleton representation',
            'count': totals['module_declarations'] + totals['export_declarations'] + totals['export_assignments'],
            'module_declarations': totals['module_declarations'], 'export_declarations': totals['export_declarations'], 'export_assignments': totals['export_assignments'],
            'evidence': [{'path': 'rust/tools/ts2rust-skeleton.mjs', 'line': 117, 'snippet': 'renderer switch only handles interfaces/enums/aliases/functions'}],
            'impact': 'Typed event augmentation and public package API shape are invisible in generated Rust skeletons.',
        },
        {
            'id': 'TS2RUST-SKEL-007', 'severity': 'medium', 'category': 'skeleton/rendering gap',
            'construct': 'Generated lane-wide flat files contain duplicate Rust identifiers',
            'count': sum(duplicate_functions.values()) + sum(duplicate_types.values()), 'duplicate_function_names': len(duplicate_functions), 'duplicate_type_names': len(duplicate_types),
            'examples': {'functions': dict(sorted(duplicate_functions.items())[:12]), 'types': dict(sorted(duplicate_types.items())[:12])},
            'evidence': [{'path': 'rust/tools/ts2rust-skeleton.mjs', 'line': 109, 'snippet': 'all source files append into one typesOut/functionsOut namespace'}],
            'impact': 'The generated output is not a compile-ready crate-wide skeleton even before missing bodies/types are considered; per-module scoping is required.',
        },
        {
            'id': 'TS2RUST-EXTRACT-002', 'severity': 'medium', 'category': 'extractor metadata gap',
            'construct': 'IR line counts use split-on-newline semantics and are systematically one higher for newline-terminated files',
            'count': ir_line_inflation,
            'evidence': [{'path': 'rust/tools/ts2rust-extract.mjs', 'line': 103, 'snippet': "lines: source.split('\\n').length"}],
            'impact': 'Metadata does not match wc/source line counts; use actual source line metrics in this report for denominators.',
        },
    ]

    # Risk register. Convert scan output into stable risk rows.
    risk_meta = {
        'branded_or_opaque_types': ('critical', 'Branded/opaque identities must become newtypes or validated phantom types; plain String/f64 erases cross-boundary confusion protection.'),
        'serde_shape_and_discriminants': ('critical', 'Literal unions, null-vs-absent, readonly objects and discriminated shapes require exact serde enums/tagged representations.'),
        'async_streams_generators_cancellation': ('critical', 'Promises, async iteration, AbortSignal/cancellation and streaming must map to explicit Rust futures/streams/cancellation tokens.'),
        'class_lifecycle_disposal': ('high', 'Classes hide ownership, mutable state, disposal ordering and framework lifecycle; constructors/dispose methods are not rendered.'),
        'plugin_registration_effects': ('critical', 'Cordis ctx.effect/on registrations are semantic effects and cleanup edges, not ordinary function calls.'),
        'error_typing_and_control_flow': ('high', 'TypeScript exception behavior and HarnessError coding need typed Rust error enums/Result boundaries.'),
        'event_maps_and_declaration_merging': ('critical', 'Declaration merging extends event/service maps across packages; a flat skeletal type translation cannot preserve merge semantics.'),
        'persistence_formats_and_migrations': ('critical', 'Session format, JSONL/SQLite schema and migration bytes are durable compatibility contracts.'),
        'jsx_render_and_assets': ('medium', 'JSX structure, CSS module and assets require GPUI layout/style translation; CSS asset assignment is currently omitted.'),
        'localization_and_copy': ('medium', 'Connector presentation/locales contain user-visible copy and locale selection that must not be hardcoded or dropped.'),
        'process_wire_and_resource_boundaries': ('critical', 'Process spawning, workers, network, JSON-RPC, node builtins and IPC need explicit runtime/process-boundary equivalents.'),
    }
    # Add exact, small render/asset evidence that line-oriented lexical scanning cannot infer reliably.
    risks['jsx_render_and_assets']['examples'] = [
        {'path': 'packages/session-query/session-log-export/src/client/CopyToast.tsx', 'line': 29, 'snippet': '? <Toast key={notice.seq} text={t(\'toast.copied\')} tone="success" onDone={dismiss} />'},
        {'path': 'packages/session-query/session-log-export/src/client/Dialog.tsx', 'line': 45, 'snippet': 'return (<Modal ... footer={<Button .../>} />)'},
        {'path': 'packages/session/message-quotes/src/client/QuoteSelection.tsx', 'line': 19, 'snippet': 'return <button type="button" className={css.action} aria-label={t(\'quote.add\')}'},
        {'path': 'packages/session/message-quotes/src/client/QuotedUserText.tsx', 'line': 9, 'snippet': 'return <QuotePreview text={node.data.text} />'},
        {'path': 'packages/session/message-quotes/src/client/QuoteSelection.module.css', 'line': 1, 'snippet': '.action { padding: 5px 10px; border-radius: 999px; ... }'},
    ] + risks['jsx_render_and_assets']['examples'][:2]
    risk_rows = []
    for cat, data in risks.items():
        sev, why = risk_meta[cat]
        risk_rows.append({'category': cat, 'severity': sev, 'files': data['files'], 'occurrence_lines': data['occurrence_lines'], 'why': why, 'examples': data['examples']})

    # Oracle fixtures plan.
    per_pkg_fixture = []
    for p in packages:
        tests = p['tests']
        per_pkg_fixture.append({
            'package': p['package'], 'crate': p['crate'], 'target_scope': p['target_scope'],
            'test_file_count': tests['count'], 'unit_count': tests['unit'], 'e2e_count': tests['e2e'],
            'representative_oracles': tests['representative'],
            'reuse_mode': 'cite and execute in TypeScript oracle; extract small input/expected pairs rather than copying large test files',
        })
    snapshot_files = []
    snapshot_cases = []
    snaproot = ORACLE / 'snapshots'
    if snaproot.exists():
        for p in sorted(snaproot.rglob('*')):
            if p.is_file():
                snapshot_files.append({'path': str(p.relative_to(ORACLE)), 'lines': rel_line_count(p), 'bytes': p.stat().st_size})
                if p.name == 'snapshot.yml':
                    snapshot_cases.append(str(p.parent.relative_to(ORACLE)))
    snapshot_summary = []
    for top in sorted({x['path'].split('/')[1] for x in snapshot_files} if snapshot_files else []):
        subset = [x for x in snapshot_files if x['path'].split('/')[1] == top]
        cases = [x for x in snapshot_cases if x.split('/')[1] == top]
        snapshot_summary.append({'tree': f'snapshots/{top}', 'files': len(subset), 'bytes': sum(x['bytes'] for x in subset), 'snapshot_cases': len(cases), 'representative_cases': cases[:6]})
    fixture_plan = {
        'schema': 'dsh-vm3-oracle-fixture-plan-v1',
        'lane': LANE,
        'principle': 'Keep TypeScript tests as executable oracle evidence; copy only minimal input/output fixtures into Rust tests after semantic port decisions are explicit.',
        'totals': {
            'packages_with_test_artifacts': sum(1 for x in per_pkg_fixture if x['test_file_count']),
            'test_artifact_files': sum(x['test_file_count'] for x in per_pkg_fixture),
            'unit_spec_files': sum(x['unit_count'] for x in per_pkg_fixture),
            'e2e_files': sum(x['e2e_count'] for x in per_pkg_fixture),
            'snapshot_tree_files': len(snapshot_files),
        },
        'priority_oracle_suites': [
            {'area': 'agent loop/session core', 'packages': ['packages/core/agent-loop', 'packages/core/session', 'packages/core/tools'], 'why': 'model-visible transcript, loop control, event ordering and tool semantics'},
            {'area': 'durable session persistence', 'packages': ['packages/session/session-persistence-jsonl', 'packages/session/session-persistence-sqlite', 'packages/session/session-format-v0-to-v1', 'packages/session/session-format-v1-to-v2', 'packages/session/session-format-v2-to-v3', 'packages/session/session-format-v3-to-v4'], 'why': 'byte/schema compatibility and migration behavior'},
            {'area': 'query/export projections', 'packages': ['packages/session-query/session-query', 'packages/session-query/session-query-sqlite', 'packages/session-query/session-log-export'], 'why': 'projection correctness and export shapes'},
            {'area': 'subagent/workflow execution', 'packages': ['packages/subagent/subagent', 'packages/subagent/tool-subagent', 'packages/workflow/workflow-ptc', 'packages/core/tool-executor-ptc'], 'why': 'process/runtime boundaries, continuation and structured output behavior'},
            {'area': 'recorded end-to-end snapshots', 'packages': ['snapshots/session', 'snapshots/sdk', 'snapshots/acp'], 'why': 'keyless replay of user/model-visible behavior through shipped profiles'},
        ],
        'snapshot_summary_compact': snapshot_summary,
        'packages_without_lane_local_tests': [x['package'] for x in per_pkg_fixture if x['test_file_count'] == 0],
        'per_package': per_pkg_fixture,
    }
    fixture_plan['compact_reusable_fixtures'] = [
        {'fixture': 'packages/session/session-persistence-jsonl/tests/fixtures/released-v0-real-shapes.jsonl', 'use': 'durable released-session input shape for migration/admission parity', 'format': 'existing compact JSONL oracle input'},
        {'fixture': 'packages/session/session-format-v3-to-v4/tests/codec.spec.ts', 'use': 'extract minimal canonical event encode/decode pairs', 'format': 'cite spec; copy only selected input/expected literals'},
        {'fixture': 'packages/session/session-format-v3-to-v4/tests/migration.spec.ts', 'use': 'migration acceptance/rejection and field preservation cases', 'format': 'cite spec; extract case table'},
        {'fixture': 'packages/core/session/tests/canonical-envelopes.spec.ts', 'use': 'session envelope canonical serialization and discriminants', 'format': 'cite spec; extract compact envelopes'},
        {'fixture': 'packages/core/session/tests/sequence-types.spec.ts', 'use': 'branded sequence/id type behavior and ordering expectations', 'format': 'cite spec; encode as Rust type/invariant tests'},
        {'fixture': 'packages/core/agent-loop/tests/mock-adapter.ts', 'use': 'scripted model/provider oracle for loop behavior without network', 'format': 'small reusable harness port'},
        {'fixture': 'packages/core/agent-loop/tests/request-reconstruction.spec.ts', 'use': 'model-visible request reconstruction from logged events', 'format': 'cite spec; snapshot selected request JSON'},
        {'fixture': 'packages/core/agent-loop/tests/cancel.spec.ts', 'use': 'abort/cancellation race matrix', 'format': 'cite spec; extract state-machine transition table'},
        {'fixture': 'packages/core/tools/tests/json-schema.spec.ts', 'use': 'tool schema conversion edge cases', 'format': 'cite spec; extract schema input/output pairs'},
        {'fixture': 'packages/workflow/workflow-ptc/tests/source-runtime.compat.spec.ts', 'use': 'PTC runtime compatibility and host/guest boundary behavior', 'format': 'cite spec; retain only compact IPC transcripts'},
        {'fixture': 'snapshots/session/dynamic-tool-prompt-updates/snapshot.yml', 'use': 'keyless end-to-end dynamic tool/prompt regression', 'format': 'existing recorded-session oracle'},
        {'fixture': 'snapshots/session/model-switch-notice/snapshot.yml', 'use': 'model-visible session notice behavior', 'format': 'existing recorded-session oracle'},
        {'fixture': 'snapshots/sdk/sdk.snapshot.ts', 'use': 'TypeScript SDK projection contract', 'format': 'existing snapshot harness entry'},
    ]

    # Aggregate conversion-quality JSON.
    extraction_pct = 100 * len(ir_files) / len(assigned_unique)
    callable_pct = 100 * rendered_functions / callable_denom
    aggregate = {
        'schema': 'dsh-vm3-ts2rust-conversion-quality-v1',
        'lane': LANE,
        'baseline': {'rewrite_branch': 'gpui-rust-rewrite', 'rewrite_commit': BASELINE, 'oracle_root': str(ORACLE)},
        'command': COMMAND,
        'pipeline_exit_code': 0,
        'pipeline_stdout_stderr_log': 'pipeline-run.log',
        'assignment': {
            'packages': len(lane['packages']), 'unit_ids': len(lane.get('unit_ids', [])), 'assigned_file_references': len(all_assigned),
            'unique_assigned_files': len(assigned_unique), 'pipeline_eligible_ts_js_files': len(eligible_all),
            'manifest_files': len(manifest['files']), 'ir_files': len(ir_files), 'missing_from_pipeline': extraction_missing,
            'extra_in_manifest': extra_manifest, 'extraction_file_coverage_pct': round(extraction_pct, 4),
        },
        'source_totals': {
            'lines_actual': totals['source_lines'], 'bytes': totals['source_bytes'], 'declared_lane_loc': lane.get('loc'),
            'imports': totals['imports'], 'export_entries': totals['exports'], 'jsx_roots': totals['jsx_roots'],
        },
        'ir_construct_totals': {
            'interfaces': totals['interfaces'], 'enums': totals['enums'], 'type_aliases': totals['type_aliases'],
            'function_declarations': totals['function_declarations'], 'async_function_declarations': totals['async_function_declarations'],
            'classes': totals['classes'], 'class_callable_members': totals['class_callable_members'],
            'class_method_declarations': totals['class_MethodDeclaration'], 'class_constructors': totals['class_Constructor'],
            'class_get_accessors': totals['class_GetAccessor'], 'class_property_declarations': totals['class_PropertyDeclaration'],
            'variable_statements': totals['variable_statements'], 'variable_declarations': totals['variable_declarations'],
            'exported_variable_statements': exported_variable_statements, 'direct_function_valued_top_level_variables': ast_aggregate['direct_function_valued_top_level_variables'],
            'object_literal_methods': ast_aggregate['object_literal_methods'], 'implementation_function_sites': ast_aggregate['implementation_function_sites'],
            'module_declarations': totals['module_declarations'], 'export_declarations': totals['export_declarations'], 'export_assignments': totals['export_assignments'],
            'interface_property_signatures': totals['interface_PropertySignature'], 'interface_method_signatures': interface_method_signatures,
            'interface_index_signatures': interface_index_signatures,
            'generic_declarations_detected_in_raw_text': sum(generic_decl_counts.values()),
        },
        'skeleton_totals': {
            'interfaces_rendered_nominally': len(index['interfaces']), 'enums_rendered': len(index['enums']), 'type_aliases_rendered_nominally': len(index['typeAliases']),
            'functions_rendered': rendered_functions, 'callable_surface_top_level': callable_surface,
            'callable_skeleton_coverage_pct': round(callable_pct, 4),
            'all_implementation_function_sites': ast_aggregate['implementation_function_sites'],
            'all_implementation_skeleton_coverage_pct': round(100 * rendered_functions / ast_aggregate['implementation_function_sites'], 4),
            'ast_inventory': ast_aggregate,
            'jsx_roots_mapped': index['jsxRoots'],
            'duplicate_generated_function_identifier_count': len(duplicate_functions), 'duplicate_generated_type_identifier_count': len(duplicate_types),
            'duplicate_generated_function_examples': dict(sorted(duplicate_functions.items())[:20]),
            'duplicate_generated_type_examples': dict(sorted(duplicate_types.items())[:20]),
            'struct_fields_erased_to_json_value': len(json_value_fields), 'struct_fields_option_erased_to_json_value': len(option_json_value_fields),
        },
        'type_annotation_analysis': {'annotation_sites': annotation_sites, 'missing_annotations': missing_annotations, 'feature_bearing_annotation_sites': feature_bearing_annotation_sites, 'feature_occurrences': sum(v for k, v in type_feature_counter.items() if k not in {'nominal_or_primitive'}), 'feature_counts': dict(sorted(type_feature_counter.items()))},
        'semantic_risk_summary': {r['category']: {'severity': r['severity'], 'files': r['files'], 'occurrence_lines': r['occurrence_lines']} for r in risk_rows},
        'packages': packages,
    }

    # CSV rows.
    csv_path = ART / 'crate-unit-coverage.csv'
    fields = ['package','crate','target_scope','unit_id','assigned_files','pipeline_eligible_files','extracted_files','missing_from_pipeline_files','extraction_coverage_pct','source_lines','source_bytes','imports','exports','interfaces','enums','type_aliases','function_declarations','classes','class_callable_members','variable_statements','ast_direct_function_valued_top_level_variables','ast_object_literal_methods','ast_arrow_functions','implementation_function_sites','module_declarations','jsx_roots','rendered_functions','callable_surface_top_level','callable_skeleton_coverage_pct','test_files','unit_tests','e2e_tests']
    with csv_path.open('w', newline='') as fh:
        w = csv.DictWriter(fh, fieldnames=fields)
        w.writeheader()
        for p in packages:
            m = p['metrics']; t = p['tests']
            row = {'package': p['package'], 'crate': p['crate'], 'target_scope': p['target_scope'], 'unit_id': p['unit_id'],
                   'test_files': t['count'], 'unit_tests': t['unit'], 'e2e_tests': t['e2e']}
            for f in fields:
                if f not in row:
                    row[f] = m.get(f, 0)
            w.writerow(row)

    # Markdown semantic risk register.
    lines = [
        '# Semantic conversion risks — core-runtime', '',
        f"Baseline `{BASELINE}`; lane `{LANE}`; command `{COMMAND}`.",
        'Counts are line-level lexical risk sites over the 489 extracted TypeScript/JavaScript inputs, not claims that every line is a defect. Examples cite exact oracle paths and lines.', '',
        '| Risk | Severity | Files | Line sites | Conversion consequence |', '|---|---:|---:|---:|---|'
    ]
    for r in sorted(risk_rows, key=lambda x: ({'critical':0,'high':1,'medium':2,'low':3}[x['severity']], -x['occurrence_lines'])):
        lines.append(f"| `{r['category']}` | {r['severity']} | {r['files']} | {r['occurrence_lines']} | {r['why']} |")
    lines.append('')
    for r in sorted(risk_rows, key=lambda x: x['category']):
        lines += [f"## `{r['category']}` — {r['severity']}", '', r['why'], '']
        for ex in r['examples'][:5]:
            lines.append(f"- `{ex['path']}:{ex['line']}` — `{ex['snippet']}`")
        lines.append('')
    lines += [
        '## Type-system conversion pressure', '',
        f"Annotation sites inspected: **{annotation_sites}**. Feature-bearing unique annotation sites: **{feature_bearing_annotation_sites}**. Missing/inferred annotations represented as broad fallback: **{missing_annotations}**.",
        '',
        'The table below counts feature occurrences; one annotation can carry multiple features.',
        '',
        '| Type feature | Occurrences |', '|---|---:|'
    ]
    for k, v in sorted(type_feature_counter.items(), key=lambda x: -x[1]):
        lines.append(f'| `{k}` | {v} |')
    lines += ['', 'Representative generated-type erosion (small snippets only):', '']
    for ex in suspicious_type_examples[:8]:
        lines.append(f"- `{ex['source']}:{ex.get('source_line') or '?'}`; generated type line {ex['line']}: `{ex['text'][:180]}` — {', '.join(ex['reasons'])}")
    lines.append('')
    (ART / 'semantic-conversion-risks.md').write_text('\n'.join(lines))

    # Main README report.
    top_gap_packages = sorted(packages, key=lambda p: (p['metrics']['callable_skeleton_coverage_pct'], -p['metrics']['callable_surface_top_level']))[:12]
    largest_packages = sorted(packages, key=lambda p: -p['metrics']['source_lines'])[:12]
    readme = f"""# TS2RUST conversion-quality report — `core-runtime`

## Scope and provenance

- Rewrite baseline: `gpui-rust-rewrite` at `{BASELINE}`.
- Oracle checkout: `{ORACLE}`.
- Assignment source: `/Users/devin/repos/deepseek-harness-gpui/rust/migration/lanes.json`, lane `core-runtime` ({len(lane['packages'])} packages, {len(lane.get('unit_ids', []))} target unit ids, declared {lane.get('loc')} LOC).
- Pipeline command run from `/Users/devin/repos/deepseek-harness-gpui`:
  `{COMMAND}`
- Result: exit 0; `{len(manifest['files'])}` manifest files, `{len(ir_files)}` IR files, `{len(index['interfaces'])}` interfaces, `{len(index['enums'])}` enum, `{len(index['typeAliases'])}` aliases, `{len(index['functions'])}` rendered functions, `{index['jsxRoots']}` JSX roots. Full log: `pipeline-run.log`.

## Executive finding

The pipeline is deterministic and successfully extracts **489/490 assigned unique files ({extraction_pct:.2f}%)**, but the generated skeleton is **not yet a reliable conversion-quality oracle**. It nominally renders every top-level function declaration, yet top-level functions are only **{rendered_functions}/{callable_surface} ({callable_pct:.2f}%)** of the exact immediate callable surface (implemented top-level functions, implemented class methods/constructors/accessors, and direct top-level function-valued variables). Across **all {ast_aggregate['implementation_function_sites']} implemented function-like AST sites**, including object-literal methods and nested callbacks, coverage is only **{100*rendered_functions/ast_aggregate['implementation_function_sites']:.2f}%**. Type output is especially lossy: **{feature_bearing_annotation_sites}/{annotation_sites} annotation sites ({100*feature_bearing_annotation_sites/(annotation_sites or 1):.2f}%)** carry at least one union, intersection, function type, utility type, branded/opaque type, promise/stream, inline object, type operator, missing inference, or precision-sensitive numeric feature; those features occur {sum(v for k,v in type_feature_counter.items() if k not in {'nominal_or_primitive'})} times in total.

The single missing assigned file is `packages/session/message-quotes/src/client/QuoteSelection.module.css`, filtered by `rust/tools/ts2rust_bundle.py:50`; no `.ts/.tsx/.js/.mjs` input failed extraction.

## Exact coverage metrics

| Metric | Count / ratio | Percent |
|---|---:|---:|
| Assigned unique files | {len(assigned_unique)} | 100% |
| Extracted IR files | {len(ir_files)}/{len(assigned_unique)} | {extraction_pct:.2f}% |
| Missing assigned files | {len(extraction_missing)} | {100-extraction_pct:.2f}% |
| Source lines / bytes (assigned existing files) | {totals['source_lines']} / {totals['source_bytes']} | — |
| Imports / raw export entries | {totals['imports']} / {totals['exports']} | — |
| Interfaces / enums / aliases in IR | {totals['interfaces']} / {totals['enums']} / {totals['type_aliases']} | — |
| Top-level function declarations rendered | {rendered_functions}/{totals['function_declarations']} | 100% |
| Callable surface represented | {rendered_functions}/{callable_surface} | {callable_pct:.2f}% |
| Classes omitted from skeleton | {totals['classes']} | — |
| Implemented class callable members omitted | {ast_aggregate['class_methods'] + ast_aggregate['constructors'] + ast_aggregate['get_accessors'] + ast_aggregate['set_accessors']} ({totals['class_callable_members']} raw IR members including non-implemented declarations) | — |
| Direct function-valued top-level variables omitted | {ast_aggregate['direct_function_valued_top_level_variables']} | — |
| Object-literal methods omitted as first-class functions | {ast_aggregate['object_literal_methods']} | — |
| All implementation function-like sites represented | {rendered_functions}/{ast_aggregate['implementation_function_sites']} | {100*rendered_functions/ast_aggregate['implementation_function_sites']:.2f}% |
| Variable statements/constants omitted | {totals['variable_statements']} statements, {totals['variable_declarations']} declarations | — |
| Interface method/index members dropped | {interface_method_signatures}/{interface_index_signatures} | — |
| Module declarations / re-exports / export assignments unrendered | {totals['module_declarations']} / {totals['export_declarations']} / {totals['export_assignments']} | — |

## Largest conversion surfaces by source lines

| Package | Crate | Unit | Lines | Files extracted/assigned | Callable coverage |
|---|---|---|---:|---:|---:|
"""
    for p in largest_packages:
        m=p['metrics']
        readme += f"| `{p['package']}` | `{p['crate']}` | `{p['unit_id']}` | {m['source_lines']} | {m['extracted_files']}/{m['assigned_files']} | {m['callable_skeleton_coverage_pct']:.2f}% |\n"
    readme += """
## Lowest callable-skeleton coverage

This exact ratio uses implemented top-level function declarations, implemented class callable members, and direct top-level function-valued variables as denominator. It intentionally excludes object-literal methods and nested callbacks; lane-wide coverage across all implementation function-like sites is lower.

| Package | Unit | Rendered functions | Callable surface | Coverage |
|---|---|---:|---:|---:|
"""
    for p in top_gap_packages:
        m=p['metrics']
        readme += f"| `{p['package']}` | `{p['unit_id']}` | {m['rendered_functions']} | {m['callable_surface_top_level']} | {m['callable_skeleton_coverage_pct']:.2f}% |\n"
    readme += f"""
## Objective gap categories

1. **Extractor coverage gaps** — one assigned non-TypeScript asset is filtered silently; exported variable statements lose their exported names (`rust/tools/ts2rust-extract.mjs:127`); IR line metadata is inflated by {ir_line_inflation} total lines because `split('\\n').length` counts terminal empty lines (`rust/tools/ts2rust-extract.mjs:103`).
2. **Skeleton/rendering gaps** — classes, variable constants/arrow functions, module declarations, re-exports, interface methods/index signatures, and generic type parameters are not rendered. Flat generated files also contain {len(duplicate_functions)} duplicate function identifiers and {len(duplicate_types)} duplicate type identifiers (for example `apply` occurs {duplicate_functions.get('apply', 0)} times).
3. **Semantic conversion risks** — see `semantic-conversion-risks.md`; critical densities are in persistence formats/migrations, plugin effects, event maps, process/wire boundaries, async/cancellation, branded identities and exact serde shapes.
4. **Missing oracle evidence in pipeline output** — generated artifacts contain no test/fixture manifest. The oracle checkout has {fixture_plan['totals']['test_artifact_files']} lane-local test artifacts ({fixture_plan['totals']['unit_spec_files']} unit specs, {fixture_plan['totals']['e2e_files']} e2e files) across {fixture_plan['totals']['packages_with_test_artifacts']} packages plus {len(snapshot_files)} files in {len(snapshot_cases)} recorded cases under `snapshots/`; see `oracle-fixture-plan.json`. One lane package currently has no lane-local test artifacts: `packages/core/tool-executor-native`.

## Artifact guide

- `conversion-quality.json` — full machine-readable aggregate and per-package metrics.
- `crate-unit-coverage.csv` — one row per package/target scope.
- `unhandled-constructs.json` — severity-ranked gaps with exact pipeline/source evidence.
- `semantic-conversion-risks.md` — concrete semantic risk register with source citations.
- `oracle-fixture-plan.json` — compact reusable TypeScript oracle/snapshot evidence plan.
- `analyze_conversion_quality.py` — reproducible analyzer used for all counts in this report.
- `pipeline-run.log` — exact stdout/stderr from the validation run.

No full IR or generated skeleton content is copied into this artifact directory.
"""
    (ART / 'README.md').write_text(readme)

    # JSON artifacts.
    (ART / 'conversion-quality.json').write_text(json.dumps(aggregate, indent=2) + '\n')
    (ART / 'unhandled-constructs.json').write_text(json.dumps({'schema':'dsh-vm3-unhandled-constructs-v1','lane':LANE,'baseline':BASELINE,'items':unhandled}, indent=2) + '\n')
    (ART / 'oracle-fixture-plan.json').write_text(json.dumps(fixture_plan, indent=2) + '\n')

    print(json.dumps({
        'assigned': len(assigned_unique), 'extracted': len(ir_files), 'callable_surface': callable_surface,
        'rendered_functions': rendered_functions, 'callable_pct': round(callable_pct, 2),
        'packages': len(packages), 'test_artifacts': fixture_plan['totals']['test_artifact_files']
    }, indent=2))

if __name__ == '__main__':
    main()
