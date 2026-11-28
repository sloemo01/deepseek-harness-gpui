#!/usr/bin/env python3
"""Conversion-quality analysis for lane ui-foundation, TS2RUST pipeline.

Inputs: lanes.json, /tmp/ts2rust-validation-ui-foundation bundle, oracle repo.
Outputs: conversion-quality.json, crate-unit-coverage.csv, unhandled-constructs.json
"""
import json, csv, os, re, sys
from collections import Counter, defaultdict

ART = '/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-conversion-ui-foundation'
REWRITE = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'
BUNDLE = '/tmp/ts2rust-validation-ui-foundation'

lanes = json.load(open(f'{REWRITE}/rust/migration/lanes.json'))['lanes']
lane = [x for x in lanes if x.get('lane') == 'ui-foundation'][0]
packages = lane['packages']

ir = json.load(open(f'{BUNDLE}/ts2rust-ir.json'))
si = json.load(open(f'{BUNDLE}/skeleton-index.json'))
types_rs = open(f'{BUNDLE}/types.generated.rs').read()
functions_rs = open(f'{BUNDLE}/functions.generated.rs').read()
jsxmap = open(f'{BUNDLE}/components.generated.jsxmap').read()
parsecheck = json.load(open('/tmp/ts2rust-parsecheck/parsecheck.json'))
pc_by_path = {x['path']: x for x in parsecheck}

ir_by_path = {f['path']: f for f in ir['files']}
ir_paths = set(ir_by_path)

# --- per-package metrics ---
rows = []
all_assigned = []
for p in packages:
    assigned = sorted(set(p['files']))
    all_assigned.extend(assigned)
    ts_assigned = [f for f in assigned if f.endswith(('.ts', '.tsx', '.js', '.mjs'))]
    nonts = [f for f in assigned if not f.endswith(('.ts', '.tsx', '.js', '.mjs'))]
    extracted = [f for f in ts_assigned if f in ir_paths]
    missing = [f for f in ts_assigned if f not in ir_paths]
    cnt = Counter()
    imports = exports = jsx = 0
    arrow_fn_vars = 0
    var_total = 0
    class_methods = 0
    iface_method_sigs = 0
    lines = bytes_ = 0
    rendered_fns = 0
    for f in extracted:
        d = ir_by_path[f]
        lines += d['lines']; bytes_ += d['bytes']
        imports += len(d['imports']); exports += len(d['exports'])
        jsx += len(d['jsxRoots'])
        for decl in d['declarations']:
            cnt[decl['kind']] += 1
            if decl['kind'] == 'FirstStatement':  # actually VariableStatement (enum aliasing)
                var_total += len(decl.get('variables', []))
                for v in decl.get('variables', []):
                    init = v.get('initializer') or ''
                    if '=>' in init:
                        arrow_fn_vars += 1
            if decl['kind'] == 'ClassDeclaration':
                class_methods += sum(1 for m in decl.get('members', []) if m['kind'] in ('MethodDeclaration', 'Constructor', 'GetAccessor', 'SetAccessor'))
            if decl['kind'] == 'InterfaceDeclaration':
                iface_method_sigs += sum(1 for m in decl.get('members', []) if m['kind'] == 'MethodSignature')
    rows.append({
        'package': p['source'], 'crate': p['crate'], 'target': p['target'],
        'target_scope': p['target_scope'], 'declared_loc': p['loc'],
        'assigned_files': len(assigned), 'ts_assigned_files': len(ts_assigned),
        'non_ts_files_excluded': len(nonts), 'extracted_files': len(extracted),
        'missing_files': missing, 'non_ts_files': nonts,
        'lines': lines, 'bytes': bytes_, 'imports': imports, 'exports': exports,
        'interfaces': cnt['InterfaceDeclaration'], 'type_aliases': cnt['TypeAliasDeclaration'],
        'functions': cnt['FunctionDeclaration'], 'classes': cnt['ClassDeclaration'],
        'variable_statements': cnt['FirstStatement'], 'variables': var_total,
        'arrow_function_variables': arrow_fn_vars,
        'class_methods': class_methods, 'interface_method_signatures': iface_method_sigs,
        'module_declarations': cnt['ModuleDeclaration'], 'export_declarations': cnt['ExportDeclaration'],
        'export_assignments': cnt['ExportAssignment'], 'jsx_roots': jsx,
    })

# duplicates across packages
dupes = sorted(f for f, c in Counter(all_assigned).items() if c > 1)

# missing-file analysis: why absent from IR
missing_all = []
for r in rows:
    for f in r['missing_files']:
        missing_all.append({'package': r['package'], 'file': f,
                            'exists_in_oracle': os.path.exists(os.path.join(ORACLE, f))})

# --- skeleton rendering gaps ---
rendered_fn_names = set(si['functions'])
extracted_fn_names = []
for f in ir['files']:
    for d in f['declarations']:
        if d['kind'] == 'FunctionDeclaration':
            extracted_fn_names.append((d['name'], f['path']))
rendered_extracted = sum(1 for n, _ in extracted_fn_names if n in rendered_fn_names)

totals = Counter()
for r in rows:
    for k, v in r.items():
        if isinstance(v, int): totals[k] += v

# Verify skeleton: variable statements & classes never rendered
var_in_skeleton = functions_rs.count('=>')  # sanity: arrow bodies wouldn't appear anyway
todo_count = functions_rs.count('todo!(')
struct_count = types_rs.count('pub struct ')
enum_count = types_rs.count('pub enum ')
type_alias_count = len(re.findall(r'^pub type ', types_rs, re.M))
serde_value_count_types = types_rs.count('serde_json::Value')
f64_count = types_rs.count('f64')

# rustType fidelity: count interface members whose type collapses
collapse_examples = []
serde_value_fields = 0
total_fields = 0
for m in re.finditer(r'pub (\w+): (serde_json::Value|[A-Za-z0-9_:<>]+),', types_rs):
    total_fields += 1
    if m.group(2) == 'serde_json::Value': serde_value_fields += 1

# --- source-level semantic risk scan ---
risk_patterns = {
    'branded_types': (re.compile(r'\bBranded<|brand\s*[,)]|declare const brand|unique symbol'), []),
    'async_generators_streams': (re.compile(r'async\s*\*|function\s*\*|yield\s|AsyncIterable|ReadableStream|EventSource|WebSocket'), []),
    'class_disposal_lifecycle': (re.compile(r'\bdispose\s*\(|\[Symbol\.dispose\]|ctx\.effect\(|ctx\.on\('), []),
    'event_maps_declaration_merging': (re.compile(r'declare module|interface \w+EventMap|EventMap\b'), []),
    'plugin_registration': (re.compile(r'export function apply|ctx\.(slots|service|effect|on)\b'), []),
    'serde_wire_json': (re.compile(r'JSON\.(parse|stringify)|z\.object|typebox|Type\.Object'), []),
    'css_modules_assets': (re.compile(r'\.module\.css|import\s+\w+\s+from\s+["\'][^"\']+\.(css|svg|png|webp)'), []),
    'localization': (re.compile(r"\bt\(['\"]"), []),
    'process_env': (re.compile(r'process\.env\.'), []),
    'error_typing': (re.compile(r'HarnessError|throw new \w*Error|catch\s*\('), []),
}
riskscan = {}
for f in ir['files']:
    if not f['path'].endswith(('.ts', '.tsx')): continue
    p = os.path.join(ORACLE, f['path'])
    if not os.path.exists(p): continue
    src = open(p, encoding='utf8').read()
    for name, (rx, _) in risk_patterns.items():
        hits = len(rx.findall(src))
        if hits:
            riskscan.setdefault(name, []).append({'file': f['path'], 'hits': hits})

# --- oracle tests ---
test_files = []
for p in packages:
    tdir = os.path.join(ORACLE, p['source'], 'tests')
    if os.path.isdir(tdir):
        for dp, _, fns in os.walk(tdir):
            for fn in fns:
                if fn.endswith(('.ts', '.tsx')):
                    fp = os.path.join(dp, fn)
                    test_files.append({'package': p['source'], 'path': os.path.relpath(fp, ORACLE),
                                       'lines': sum(1 for _ in open(fp, errors='replace'))})
    # also tests inside src
    srcdir = os.path.join(ORACLE, p['source'], 'src')
    if os.path.isdir(srcdir):
        for dp, _, fns in os.walk(srcdir):
            for fn in fns:
                if '.test.' in fn or '.spec.' in fn:
                    fp = os.path.join(dp, fn)
                    test_files.append({'package': p['source'], 'path': os.path.relpath(fp, ORACLE),
                                       'lines': sum(1 for _ in open(fp, errors='replace'))})

# tsdown.config.ts inclusion noise
tsdown_count = sum(1 for r in rows for f in ir_paths if f.startswith(r['package']) and f.endswith('tsdown.config.ts'))

out = {
    'lane': 'ui-foundation',
    'baseline': 'gpui-rust-rewrite@4e26708c6b',
    'command': 'python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane ui-foundation --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-ui-foundation',
    'packages': rows,
    'totals': dict(totals),
    'lane_assigned_file_entries': len(all_assigned),
    'lane_unique_assigned_files': len(set(all_assigned)),
    'duplicate_files_across_packages': dupes,
    'ir_file_count': ir['fileCount'],
    'missing_files': missing_all,
    'skeleton': {
        'interfaces_rendered': struct_count,
        'enums_rendered': enum_count,
        'type_aliases_rendered': type_alias_count,
        'functions_rendered_todo': todo_count,
        'extracted_function_declarations': len(extracted_fn_names),
        'extracted_functions_in_skeleton_index': len(si['functions']),
        'variable_statements_extracted': totals['variable_statements'],
        'variables_extracted': totals['variables'],
        'arrow_function_variables_extracted': totals['arrow_function_variables'],
        'classes_extracted': totals['classes'],
        'class_methods_extracted': totals['class_methods'],
        'interface_method_signatures_extracted': totals['interface_method_signatures'],
        'skeleton_field_total': total_fields,
        'skeleton_fields_serde_json_value': serde_value_fields,
        'jsx_roots_extracted': totals['jsx_roots'],
        'tsdown_config_files_in_scope': tsdown_count,
    },
    'parsecheck': {
        'files_with_parse_diagnostics': sum(1 for x in parsecheck if x['heuristicDiagCount'] > 0),
        'ts_files_parsed_as_tsx_by_heuristic': [x['path'] for x in parsecheck if x['heuristicTsx']],
    },
    'semantic_risk_scan': {k: {'files': len(v), 'hits': sum(x['hits'] for x in v)} for k, v in riskscan.items()},
    'oracle_tests': {'count': len(test_files), 'total_lines': sum(t['lines'] for t in test_files), 'files': test_files},
}
json.dump(out, open(f'{ART}/conversion-quality.json', 'w'), indent=2)

# compact riskscan detail for risk register
json.dump(riskscan, open(f'{ART}/riskscan-detail.json', 'w'), indent=1)

with open(f'{ART}/crate-unit-coverage.csv', 'w', newline='') as fh:
    w = csv.writer(fh)
    w.writerow(['package', 'crate', 'target_scope', 'declared_loc', 'assigned_files', 'ts_assigned_files',
                'extracted_files', 'missing_files', 'non_ts_files_excluded', 'lines', 'bytes',
                'imports', 'exports', 'interfaces', 'type_aliases', 'function_declarations',
                'arrow_function_variables', 'classes', 'class_methods', 'interface_method_signatures',
                'jsx_roots', 'extraction_complete'])
    for r in rows:
        w.writerow([r['package'], r['crate'], r['target_scope'], r['declared_loc'], r['assigned_files'],
                    r['ts_assigned_files'], r['extracted_files'], len(r['missing_files']),
                    r['non_ts_files_excluded'], r['lines'], r['bytes'], r['imports'], r['exports'],
                    r['interfaces'], r['type_aliases'], r['functions'], r['arrow_function_variables'],
                    r['classes'], r['class_methods'], r['interface_method_signatures'], r['jsx_roots'],
                    'yes' if not r['missing_files'] else 'no'])
print('missing ts files:', len(missing_all))
for m in missing_all[:10]: print(m)
print('dupes:', len(dupes))
print('totals:', dict(totals))
print('functions extracted:', len(extracted_fn_names), 'in index:', len(si['functions']), 'todo count:', todo_count)
print('structs:', struct_count, 'aliases rendered:', type_alias_count, 'fields serde_json::Value:', serde_value_fields, '/', total_fields)
print('test files:', len(test_files), 'lines:', sum(t['lines'] for t in test_files))
