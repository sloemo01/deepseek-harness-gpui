#!/usr/bin/env python3
"""Objective TS2RUST conversion-quality analysis for lane experimental-a.

Validation-only script. It reads generated pipeline output under /tmp and writes
compact artifacts in this directory; it never writes to either source checkout.
"""
import csv
import json
import os
import re
import subprocess
from collections import Counter, defaultdict
from pathlib import Path

ARTIFACT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-conversion-experimental-a')
REWRITE = Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
TMP = Path('/tmp/ts2rust-validation-experimental-a')
LANE = 'experimental-a'
COMMAND = 'python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane experimental-a --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-experimental-a'
BASELINE = subprocess.check_output(['git', '-C', str(REWRITE), 'rev-parse', 'HEAD'], text=True).strip()


def load_json(path):
    return json.loads(Path(path).read_text())


def line_count_bytes(path):
    data = Path(path).read_bytes()
    if not data:
        return 0, 0
    return data.count(b'\n') + (0 if data.endswith(b'\n') else 1), len(data)


def source_lines(path):
    return Path(path).read_text(encoding='utf8').splitlines()


lanes = load_json(REWRITE / 'rust/migration/lanes.json')
lane = next(x for x in lanes['lanes'] if x['lane'] == LANE)
manifest = load_json(TMP / 'bundle-manifest.json')
ir = load_json(TMP / 'ts2rust-ir.json')
index = load_json(TMP / 'skeleton-index.json')
parse_probe_path = ARTIFACT / 'parse-diagnostics.json'
parse_probe = load_json(parse_probe_path) if parse_probe_path.exists() else {'fileCount': 0, 'filesWithDiagnostics': None, 'diagnosticCount': None, 'files': []}
types_text = (TMP / 'types.generated.rs').read_text()
functions_text = (TMP / 'functions.generated.rs').read_text()
components_text = (TMP / 'components.generated.jsxmap').read_text()

assigned = sorted({f for p in lane['packages'] for f in p.get('files', [])})
manifest_files = sorted(manifest['files'])
ir_files = sorted(f['path'] for f in ir['files'])
missing = sorted(set(assigned) - set(manifest_files))
extra = sorted(set(manifest_files) - set(assigned))
file_pkg = {}
duplicate_assignments = []
for pkg in lane['packages']:
    for f in pkg.get('files', []):
        if f in file_pkg:
            duplicate_assignments.append(f)
        file_pkg[f] = pkg

# Generated-file source-section counts.
def generated_source_counts(text):
    return Counter(re.findall(r'^// source: (.+)$', text, flags=re.M))
rendered_type_sections = generated_source_counts(types_text)
rendered_function_sections = generated_source_counts(functions_text)
rendered_component_sections = generated_source_counts(components_text)

ir_by_path = {f['path']: f for f in ir['files']}
parse_diag_by_path = {f['path']: f['diagnostics'] for f in parse_probe.get('files', [])}

# Whole-lane AST/IR inventories.
decl_kind = Counter()
exported_decl_kind = Counter()
member_counts = {'interface': Counter(), 'class': Counter()}
variable_count = 0
variable_exported_count = 0
variable_function_like_count = 0
variable_arrow_occurrences = 0
variable_zod_schema_count = 0
generic_counts = Counter()
destructured_params = []
param_stats = Counter()
promise_nonasync = []
promise_top_total = 0
interface_method_promise_count = 0
aliases = Counter()
source_exts = Counter(Path(f).suffix or '<none>' for f in assigned)
missing_exts = Counter(Path(f).suffix or '<none>' for f in missing)

for f in ir['files']:
    for d in f['declarations']:
        decl_kind[d['kind']] += 1
        if d.get('exported'):
            exported_decl_kind[d['kind']] += 1
        text = d.get('text') or ''
        name = d.get('name')
        if d['kind'] in ('InterfaceDeclaration', 'ClassDeclaration', 'TypeAliasDeclaration', 'FunctionDeclaration') and name:
            head = text[:240]
            if re.search(r'\b' + re.escape(name) + r'\s*<', head):
                generic_counts[d['kind']] += 1
        if d['kind'] == 'InterfaceDeclaration':
            for m in d.get('members', []):
                member_counts['interface'][m.get('kind')] += 1
                if m.get('kind') == 'MethodSignature' and (m.get('type') or '').startswith('Promise<'):
                    interface_method_promise_count += 1
        if d['kind'] == 'ClassDeclaration':
            for m in d.get('members', []):
                member_counts['class'][m.get('kind')] += 1
                for p in m.get('params') or []:
                    param_stats['class_params'] += 1
                    param_stats['class_optional'] += bool(p.get('optional'))
                    param_stats['class_default'] += p.get('default') is not None
                    param_stats['class_variadic'] += bool(p.get('variadic'))
                    if p['name'].startswith(('{', '[')):
                        destructured_params.append({'path': f['path'], 'owner': (d.get('name') or '<anon>') + '.' + (m.get('name') or '<constructor>'), 'parameter': p['name']})
        if d['kind'] == 'FirstStatement':
            for v in d.get('variables', []):
                variable_count += 1
                variable_exported_count += bool(d.get('exported'))
                init = v.get('initializer') or ''
                arrows = init.count('=>')
                functions = len(re.findall(r'\bfunction\b', init))
                variable_arrow_occurrences += arrows
                if arrows or functions:
                    variable_function_like_count += 1
                if re.search(r'\bz\s*\.\s*object\s*\(', init):
                    variable_zod_schema_count += 1
        if d['kind'] == 'FunctionDeclaration':
            if (d.get('returnType') or '').startswith('Promise<'):
                promise_top_total += 1
                if not d.get('async'):
                    promise_nonasync.append({'path': f['path'], 'function': d.get('name'), 'returnType': d.get('returnType')})
            for p in d.get('params') or []:
                param_stats['top_params'] += 1
                param_stats['top_optional'] += bool(p.get('optional'))
                param_stats['top_default'] += p.get('default') is not None
                param_stats['top_variadic'] += bool(p.get('variadic'))
                if p['name'].startswith(('{', '[')):
                    destructured_params.append({'path': f['path'], 'owner': d.get('name'), 'parameter': p['name']})
        if d['kind'] == 'TypeAliasDeclaration':
            a = d.get('aliasType') or ''
            aliases['total'] += 1
            aliases['union'] += '|' in a
            aliases['intersection'] += '&' in a
            aliases['function_type'] += '=>' in a
            aliases['object_literal'] += a.strip().startswith('{')
            aliases['typeof'] += a.startswith('typeof')
            aliases['branded'] += 'Branded' in a

# Decorator scan: decorators are present in source but absent from modifiers in the IR.
decorator_hits = []
for path in ir_files:
    for no, line in enumerate(source_lines(ORACLE / path), 1):
        if re.match(r'\s*@[A-Z][A-Za-z0-9_]*(?:\(|\s*$)', line):
            decorator_hits.append({'path': path, 'line': no, 'text': line.strip()})

# Async generator constructs are line-based source evidence because the extractor does not record generator markers.
async_generator_rx = re.compile(r'\basync\s+(?:function\s*)?\*')
async_generator_hits = []
for path in ir_files:
    for no, line in enumerate(source_lines(ORACLE / path), 1):
        if async_generator_rx.search(line):
            async_generator_hits.append({'path': path, 'line': no, 'text': line.strip()})

# Semantic risk scans. Counts are exact matching lines over assigned extracted source files, not estimates.
scan_categories = {
    'branded_opaque_types': r'\bBranded(?:Number)?\s*<|\bbrand(?:String|Number)\s*\(',
    'schema_validation_and_serde': r'\bz\s*\.\s*(?:object|discriminatedUnion|literal|enum)\s*\(|JSON\.(?:parse|stringify)\s*\(|\bbase64\b',
    'async_streams_cancellation': r'\basync\s*\*|\bAsyncIterable\b|\bReadableStream\b|\bAbort(?:Signal|Controller)\b|\bfor\s+await\b|Promise\.withResolvers|Promise\.allSettled',
    'class_lifecycle_disposal': r'\bdispose\s*\(|\bclose\s*\(|ctx\.effect\s*\(|new\s+AbortController|\bfinally\b',
    'plugin_registration_effects': r'\bctx\.effect\s*\(|\bctx\.on\s*\(|\bctx\.plugin\s*\(|\.register(?:ion)?\s*\(|export\s+function\s+apply\b',
    'typed_errors': r'\bextends\s+Error\b|\bnew\s+(?:HarnessError|RemoteError|NativeError|AggregateError)|ERROR_CODES|override\s+name\s*=|\bcause\s*:',
    'event_module_merging': r'\bdeclare\s+module\b|EventMap|interface\s+\w*Events\b|\.on(?:ce)?\s*\(',
    'persistence_format': r'SESSION_FORMAT|SCHEMA_VERSION|session\.jsonl|\.jsonl\b|withState\s*\(|\bpersistent\b|\bmigration\b',
    'process_wire_boundary': r'child_process|\bspawn\s*\(|Worker\s*\(|postMessage|WebSocket|JSON-RPC|jsonrpc|\bfetch\s*\(|\bRemote\b|\bMCP\b|\bMcp\b|\bstdio\b',
    'localization_assets': r'\bt\s*\(|\bLocale\b|\blocale\b|\.module\.css|\.css\b',
}
semantic_scan = {}
for category, pattern in scan_categories.items():
    rx = re.compile(pattern)
    hits = []
    files = set()
    count = 0
    for path in ir_files:
        for no, line in enumerate(source_lines(ORACLE / path), 1):
            if rx.search(line):
                count += 1
                files.add(path)
                if len(hits) < 8:
                    hits.append({'path': path, 'line': no, 'text': line.strip()[:180]})
    semantic_scan[category] = {'matching_lines': count, 'files': len(files), 'examples': hits}

# Per package/scope rows.
rows = []
missing_by_pkg = defaultdict(list)
for f in missing:
    missing_by_pkg[file_pkg[f]['source']].append(f)

for pkg in sorted(lane['packages'], key=lambda p: p['source']):
    files = sorted(pkg.get('files', []))
    extracted = [f for f in files if f in ir_by_path]
    miss = [f for f in files if f not in ir_by_path]
    assigned_lines = assigned_bytes = extracted_lines = extracted_bytes = 0
    missing_lines = missing_bytes = 0
    for f in files:
        lc, bc = line_count_bytes(ORACLE / f)
        assigned_lines += lc
        assigned_bytes += bc
        if f in ir_by_path:
            extracted_lines += lc
            extracted_bytes += bc
        else:
            missing_lines += lc
            missing_bytes += bc
    counts = Counter()
    for f in extracted:
        file_ir = ir_by_path[f]
        counts['imports'] += len(file_ir['imports'])
        counts['ir_export_entries'] += len(file_ir['exports'])
        counts['jsx_roots'] += len(file_ir.get('jsxRoots', []))
        counts['parse_diagnostics'] += len(parse_diag_by_path.get(f, []))
        counts['rendered_functions'] += rendered_function_sections[f]
        counts['rendered_type_sections'] += rendered_type_sections[f]
        counts['rendered_component_sections'] += rendered_component_sections[f]
        for d in file_ir['declarations']:
            key = {
                'InterfaceDeclaration': 'interfaces',
                'EnumDeclaration': 'enums',
                'TypeAliasDeclaration': 'type_aliases',
                'FunctionDeclaration': 'functions_extracted',
                'ClassDeclaration': 'classes',
                'FirstStatement': 'variable_statements',
                'ExportDeclaration': 'export_declarations',
                'ExportAssignment': 'export_assignments',
                'ModuleDeclaration': 'module_declarations',
            }.get(d['kind'])
            if key:
                counts[key] += 1
            if d['kind'] == 'FirstStatement':
                counts['variables'] += len(d.get('variables', []))
            if d['kind'] == 'ClassDeclaration':
                for m in d.get('members', []):
                    if m.get('kind') == 'MethodDeclaration': counts['class_methods'] += 1
                    elif m.get('kind') == 'Constructor': counts['constructors'] += 1
                    elif m.get('kind') == 'PropertyDeclaration': counts['class_properties'] += 1
                    elif m.get('kind') == 'GetAccessor': counts['get_accessors'] += 1
            if d['kind'] == 'InterfaceDeclaration':
                for m in d.get('members', []):
                    if m.get('kind') == 'MethodSignature': counts['interface_method_signatures'] += 1
                    elif m.get('kind') == 'PropertySignature': counts['interface_property_signatures'] += 1
                    elif m.get('kind') == 'CallSignature': counts['interface_call_signatures'] += 1
                    elif m.get('kind') == 'IndexSignature': counts['interface_index_signatures'] += 1
    row = {
        'package': pkg['source'],
        'crate': pkg['crate'],
        'target': pkg['target'],
        'target_scope': pkg['target_scope'],
        'lane_loc': pkg.get('loc'),
        'assigned_files': len(files),
        'extracted_files': len(extracted),
        'missing_files': len(miss),
        'file_coverage_pct': round(100 * len(extracted) / len(files), 2) if files else 100.0,
        'assigned_lines': assigned_lines,
        'extracted_lines': extracted_lines,
        'missing_lines': missing_lines,
        'line_coverage_pct': round(100 * extracted_lines / assigned_lines, 2) if assigned_lines else 100.0,
        'assigned_bytes': assigned_bytes,
        'extracted_bytes': extracted_bytes,
        'missing_bytes': missing_bytes,
        'byte_coverage_pct': round(100 * extracted_bytes / assigned_bytes, 2) if assigned_bytes else 100.0,
        'extraction_failures': 0,
        **{k: counts[k] for k in [
            'imports','ir_export_entries','interfaces','enums','type_aliases','functions_extracted','rendered_functions','classes','class_methods','constructors','class_properties','get_accessors','variable_statements','variables','interface_property_signatures','interface_method_signatures','interface_call_signatures','interface_index_signatures','export_declarations','export_assignments','module_declarations','jsx_roots','rendered_type_sections','rendered_component_sections','parse_diagnostics'
        ]},
        'missing_file_list': miss,
    }
    rows.append(row)

# Totals.
def total(key):
    return sum(r[key] for r in rows)
aggregate = {
    'lane': LANE,
    'baseline': {'rewrite_commit': BASELINE, 'lane_definition': 'rust/migration/lanes.json:2395'},
    'command': COMMAND,
    'packages': len(rows),
    'assigned_files': len(assigned),
    'manifest_files': len(manifest_files),
    'ir_files': len(ir_files),
    'skeleton_index_sources': len(index['sources']),
    'manifest_file_count_field': manifest['file_count'],
    'ir_file_count_field': ir['fileCount'],
    'manifest_ir_path_sets_equal': sorted(manifest_files) == sorted(ir_files),
    'manifest_skeleton_source_path_sets_equal': sorted(manifest_files) == sorted(x['path'] for x in index['sources']),
    'missing_files': len(missing),
    'extra_files': len(extra),
    'duplicate_assignment_paths': len(duplicate_assignments),
    'file_coverage_pct': round(100 * len(ir_files) / len(assigned), 2),
    'assigned_lines': total('assigned_lines'),
    'extracted_lines': total('extracted_lines'),
    'missing_lines': total('missing_lines'),
    'line_coverage_pct': round(100 * total('extracted_lines') / total('assigned_lines'), 2),
    'assigned_bytes': total('assigned_bytes'),
    'extracted_bytes': total('extracted_bytes'),
    'missing_bytes': total('missing_bytes'),
    'byte_coverage_pct': round(100 * total('extracted_bytes') / total('assigned_bytes'), 2),
    'lane_loc_metadata': lane['loc'],
    'extraction_failures': 0,
    'parse_diagnostics': parse_probe.get('diagnosticCount'),
    'imports': total('imports'),
    'ir_export_entries': total('ir_export_entries'),
    'interfaces': total('interfaces'),
    'enums': total('enums'),
    'type_aliases': total('type_aliases'),
    'functions_extracted': total('functions_extracted'),
    'functions_rendered': len(re.findall(r'\bfn\s+[A-Za-z_][A-Za-z0-9_]*', functions_text)),
    'todo_bodies': functions_text.count('todo!'),
    'classes': total('classes'),
    'class_methods': total('class_methods'),
    'constructors': total('constructors'),
    'class_properties': total('class_properties'),
    'get_accessors': total('get_accessors'),
    'variable_statements': total('variable_statements'),
    'variables': variable_count,
    'exported_variables_in_exported_statements': variable_exported_count,
    'variable_function_like_initializers': variable_function_like_count,
    'arrow_tokens_inside_variable_initializers': variable_arrow_occurrences,
    'zod_object_variable_initializers': variable_zod_schema_count,
    'interface_property_signatures': total('interface_property_signatures'),
    'interface_method_signatures': total('interface_method_signatures'),
    'interface_call_signatures': total('interface_call_signatures'),
    'interface_index_signatures': total('interface_index_signatures'),
    'interface_method_promise_returns': interface_method_promise_count,
    'export_declarations': total('export_declarations'),
    'export_assignments': total('export_assignments'),
    'module_declarations': total('module_declarations'),
    'jsx_roots': total('jsx_roots'),
    'tsx_files': sum(1 for f in assigned if f.endswith('.tsx')),
    'css_files_assigned': source_exts['.css'],
    'python_files_assigned': source_exts['.py'],
    'decorator_lines': len(decorator_hits),
    'decorator_files': len({x['path'] for x in decorator_hits}),
    'async_generator_constructs': len(async_generator_hits),
    'async_generator_files': len({x['path'] for x in async_generator_hits}),
    'generic_interfaces': generic_counts['InterfaceDeclaration'],
    'generic_type_aliases': generic_counts['TypeAliasDeclaration'],
    'generic_classes': generic_counts['ClassDeclaration'],
    'generic_functions': generic_counts['FunctionDeclaration'],
    'promise_returning_top_functions': promise_top_total,
    'nonasync_promise_returning_top_functions': len(promise_nonasync),
    'destructured_parameters': len(destructured_params),
    'destructured_parameter_files': len({x['path'] for x in destructured_params}),
    'type_alias_shape_counts': dict(aliases),
}

# Duplicate rendered names in single global skeleton files.
def duplicate_name_stats(text, pattern):
    names = re.findall(pattern, text)
    counts = Counter(names)
    duplicates = {k: v for k, v in counts.items() if v > 1}
    return {'rendered': len(names), 'unique': len(counts), 'duplicate_name_count': len(duplicates), 'extra_duplicate_declarations': sum(v - 1 for v in duplicates.values()), 'top_duplicates': sorted(duplicates.items(), key=lambda x: (-x[1], x[0]))[:12]}
aggregate['type_name_collisions'] = duplicate_name_stats(types_text, r'\b(?:struct|enum|type)\s+([A-Za-z_][A-Za-z0-9_]*)')
aggregate['function_name_collisions'] = duplicate_name_stats(functions_text, r'\bfn\s+([A-Za-z_][A-Za-z0-9_]*)')
aggregate['serde_json_value_occurrences'] = {'types': types_text.count('serde_json::Value'), 'functions': functions_text.count('serde_json::Value')}

# Test/oracle scan.
def scan_oracle_tests(pkg_source):
    root = ORACLE / pkg_source
    all_tests, executable, fixtures = [], [], []
    ts_js_executable, python_executable = 0, 0
    if root.is_dir():
        for dp, dn, fs in os.walk(root):
            dn[:] = [d for d in dn if d not in ('node_modules', 'lib', 'dist')]
            for fn in fs:
                full = Path(dp) / fn
                rel = full.relative_to(ORACLE).as_posix()
                parts = rel.split('/')
                in_tests = 'tests' in parts or 'test' in parts
                if in_tests:
                    all_tests.append(rel)
                is_ts_js_executable = bool(re.search(r'\.(spec|e2e)\.[cm]?[jt]sx?$', fn))
                is_python_executable = bool(re.match(r'test_.*\.py$', fn) or fn.endswith('_e2e.py'))
                if is_ts_js_executable or is_python_executable:
                    executable.append(rel)
                    ts_js_executable += is_ts_js_executable
                    python_executable += is_python_executable
                local = full.relative_to(root).as_posix().lower()
                local_parts = local.split('/')
                # Fixture evidence is restricted to test trees; production files in
                # session-snapshot or fixture-manifest packages are implementation, not oracle data.
                if in_tests and ('fixtures' in local_parts or 'snapshots' in local_parts or 'fixture' in fn.lower() or '.expected' in fn.lower() or fn.lower() in ('snapshot.yml', 'snapshot.yaml')):
                    fixtures.append(rel)
    priority_words = ('protocol', 'frame', 'wire', 'dispose', 'lifecycle', 'cancel', 'storage', 'snapshot', 'session', 'locale', 'client.spec.tsx', 'provider', 'composition')
    def score(path):
        low = path.lower()
        return sum(3 for w in priority_words if w in low) + (2 if re.search(r'\.(spec|e2e)\.', low) else 0)
    selected = sorted(set(executable + fixtures), key=lambda p: (-score(p), p))[:6]
    return {
        'oracle_test_files': len(set(all_tests)),
        'executable_spec_or_e2e_files': len(set(executable)),
        'executable_ts_js_spec_or_e2e_files': ts_js_executable,
        'executable_python_test_or_e2e_files': python_executable,
        'fixture_or_snapshot_files': len(set(fixtures)),
        'compact_reusable_evidence': selected,
    }

for row in rows:
    row.update(scan_oracle_tests(row['package']))

oracle_totals = {
    'packages_with_executable_spec_or_e2e': sum(1 for r in rows if r['executable_spec_or_e2e_files'] > 0),
    'packages_without_executable_spec_or_e2e': sum(1 for r in rows if r['executable_spec_or_e2e_files'] == 0),
    'oracle_test_files': sum(r['oracle_test_files'] for r in rows),
    'executable_spec_or_e2e_files': sum(r['executable_spec_or_e2e_files'] for r in rows),
    'executable_ts_js_spec_or_e2e_files': sum(r['executable_ts_js_spec_or_e2e_files'] for r in rows),
    'executable_python_test_or_e2e_files': sum(r['executable_python_test_or_e2e_files'] for r in rows),
    'fixture_or_snapshot_files': sum(r['fixture_or_snapshot_files'] for r in rows),
}
aggregate['oracle_evidence'] = oracle_totals

# Compact generated snippets proving renderer corruption.
def first_generated_line(prefix):
    for no, line in enumerate(types_text.splitlines(), 1):
        if line.startswith(prefix):
            return {'generated_path': 'types.generated.rs', 'generated_line': no, 'text': line}
    return None

generated_evidence = {
    'browser_session_error_code_alias': first_generated_line('pub type BrowserSessionErrorCode'),
    'browser_mcp_config_alias': first_generated_line('pub type BrowserMcpConfig'),
    'tunnel_inbound_frame_alias': first_generated_line('pub type TunnelInboundFrame'),
    'cua_application_id_alias': first_generated_line('pub type CuaApplicationId'),
    'branded_alias': first_generated_line('pub type Branded'),
}

missing_file_details = []
for f in missing:
    lc, bc = line_count_bytes(ORACLE / f)
    missing_file_details.append({'path': f, 'lines': lc, 'bytes': bc, 'extension': Path(f).suffix})

unhandled = [
    {
        'id': 'input-file-exclusion-css-native',
        'severity': 'high',
        'category': 'extractor-input-coverage',
        'count': len(missing),
        'metrics': {'files': len(missing), 'lines': aggregate['missing_lines'], 'bytes': aggregate['missing_bytes'], 'extensions': dict(missing_exts)},
        'pipeline_evidence': ['rust/tools/ts2rust_bundle.py:50 keeps only .ts/.tsx/.js/.mjs before extraction'],
        'source_evidence': missing_file_details,
        'impact': '29 exact CSS render contracts and one macOS native build helper never enter bundle-manifest.json, IR, skeleton-index, or JSX mapping.',
        'recommendation': 'Split source-code extraction from asset carrying: include byte-exact asset manifests and native helper files in the lane bundle, or explicitly classify them as non-code inputs.',
    },
    {
        'id': 'remote-decorators-dropped',
        'severity': 'critical',
        'category': 'extractor-coverage-gap',
        'count': len(decorator_hits),
        'metrics': {'decorator_lines': len(decorator_hits), 'files': len({x['path'] for x in decorator_hits})},
        'pipeline_evidence': ['rust/tools/ts2rust-extract.mjs:27-29 records only type/modifier text; no decorator extraction exists', 'rust/tools/ts2rust-extract.mjs:85-93 records member bodies/modifiers but not decorators'],
        'source_evidence': decorator_hits[:12],
        'impact': '@Remote and stream-mode metadata have no structured IR representation, so host/client RPC exposure can silently disappear in a port.',
        'recommendation': 'Extract decorator expression text and arguments for classes/members/parameters and expose them in skeleton metadata.',
    },
    {
        'id': 'variable-statement-kind-mismatch',
        'severity': 'critical',
        'category': 'skeleton-rendering-gap',
        'count': variable_count,
        'metrics': {'variable_declarations': variable_count, 'function_like_initializers': variable_function_like_count, 'arrow_tokens_inside_initializers': variable_arrow_occurrences, 'zod_object_initializers': variable_zod_schema_count, 'variable_statements': decl_kind['FirstStatement']},
        'pipeline_evidence': ['rust/tools/ts2rust-extract.mjs:23 uses TypeScript enum reverse lookup, which emits FirstStatement for variable statements in this lane', 'rust/tools/ts2rust-skeleton.mjs:99-106 renders only FunctionDeclaration or literal VariableStatement and otherwise returns null'],
        'source_evidence': [
            {'path': 'packages/experimental/cua/src/application-access.ts', 'line': 14, 'text': 'export const ApplicationAuthorizationResult = z.object({'},
            {'path': 'packages/experimental/api-speech-to-text/src/index.ts', 'line': 30, 'text': 'static Config: z<Config> = z.object({'},
        ],
        'impact': 'Runtime schemas, constants, arrow-function exports, plugin configuration and object-shaped service factories are absent from both skeletons even though the IR stores their initializers.',
        'recommendation': 'Normalize ts.isVariableStatement to a stable kind string instead of relying on reverse enum naming, then render constants and function-valued variables explicitly.',
    },
    {
        'id': 'class-implementations-not-rendered',
        'severity': 'critical',
        'category': 'skeleton-rendering-gap',
        'count': decl_kind['ClassDeclaration'],
        'metrics': {'classes': decl_kind['ClassDeclaration'], 'methods': member_counts['class']['MethodDeclaration'], 'constructors': member_counts['class']['Constructor'], 'properties': member_counts['class']['PropertyDeclaration'], 'get_accessors': member_counts['class']['GetAccessor']},
        'pipeline_evidence': ['rust/tools/ts2rust-extract.mjs:119-120 preserves class members in IR', 'rust/tools/ts2rust-skeleton.mjs:116-121 renders interfaces/enums/type aliases/top-level functions only; no ClassDeclaration branch exists'],
        'source_evidence': [
            {'path': 'packages/experimental/browser-use-runtime/src/index.ts', 'line': 70, 'text': 'export class SessionResources<T> {'},
            {'path': 'packages/experimental/cua/src/application-access.ts', 'line': 41, 'text': 'export class ApplicationAccess {'},
        ],
        'impact': 'Most lifecycle, disposal, service registration and state-machine behavior in the lane has no skeleton anchor.',
        'recommendation': 'Render struct/impl skeletons for class state, constructors, methods, getters, static configuration and disposal paths, preserving privacy and ownership notes.',
    },
    {
        'id': 'interface-callable-members-omitted',
        'severity': 'high',
        'category': 'extractor-and-skeleton-gap',
        'count': member_counts['interface']['MethodSignature'] + member_counts['interface']['CallSignature'] + member_counts['interface']['IndexSignature'],
        'metrics': {'property_signatures': member_counts['interface']['PropertySignature'], 'method_signatures': member_counts['interface']['MethodSignature'], 'call_signatures': member_counts['interface']['CallSignature'], 'index_signatures': member_counts['interface']['IndexSignature'], 'promise_returning_method_signatures': interface_method_promise_count},
        'pipeline_evidence': ['rust/tools/ts2rust-extract.mjs:85-93 does not collect parameters for MethodSignature nodes', 'rust/tools/ts2rust-skeleton.mjs:59-66 renders only named PropertySignature members'],
        'source_evidence': [{'path': 'packages/experimental/client-ui-forge/src/lenses.ts', 'line': 32, 'text': 'track<T>(run: Promise<T>): Promise<T>'}],
        'impact': 'Service interfaces collapse into data structs; callable capability seams and promise-returning contracts are structurally absent.',
        'recommendation': 'Extract method parameters/return types for MethodSignature and render trait methods or explicit closure fields with object-safety review.',
    },
    {
        'id': 'generics-erased',
        'severity': 'critical',
        'category': 'semantic-type-conversion-risk',
        'count': sum(generic_counts.values()),
        'metrics': dict(generic_counts),
        'pipeline_evidence': ['rust/tools/ts2rust-extract.mjs:110 does not record typeParameters', 'rust/tools/ts2rust-skeleton.mjs:56-67 and 99-105 render names/signatures without generic parameter lists'],
        'source_evidence': [
            {'path': 'packages/experimental/browser-use-runtime/src/index.ts', 'line': 14, 'text': 'export interface OwnedSessionResource<T> {'},
            {'path': 'packages/experimental/browser-use-runtime/src/index.ts', 'line': 51, 'text': 'function awaitOperation<T>(operation: Promise<T>, signal: AbortSignal): Promise<T> {'},
            {'path': 'packages/experimental/client-ui-forge/src/lenses.ts', 'line': 32, 'text': 'track<T>(run: Promise<T>): Promise<T>'},
        ],
        'generated_evidence': [{'path': 'types.generated.rs', 'line': None, 'text': 'pub struct OwnedSessionResource { pub value: T, ... } — T is undeclared'}],
        'impact': 'Generated skeletons contain undeclared type parameters or erase type safety at exactly the ownership/resource seams.',
        'recommendation': 'Preserve type parameter names, constraints and defaults in IR; render Rust generics and variance/lifetime implications explicitly.',
    },
    {
        'id': 'union-intersection-brand-type-corruption',
        'severity': 'critical',
        'category': 'semantic-type-conversion-risk',
        'count': aliases['union'] + aliases['intersection'],
        'metrics': dict(aliases),
        'pipeline_evidence': ['rust/tools/ts2rust-skeleton.mjs:34 removes union branches textually but does not construct sum types', 'rust/tools/ts2rust-skeleton.mjs:52 concatenates the leading identifier of unknown types', 'rust/tools/ts2rust-skeleton.mjs:89-97 falls back to a single Rust type alias for non-literal unions'],
        'source_evidence': [
            {'path': 'packages/experimental/webworker-runtime/src/transport/frames.ts', 'line': 59, 'text': 'export type TunnelInboundFrame ='},
            {'path': 'packages/experimental/cua/src/application-types.ts', 'line': 5, 'text': "export type CuaApplicationId = Branded<'CuaApplicationId'>"},
            {'path': 'packages/util/brand/src/index.ts', 'line': 18, 'text': 'export type Branded<B extends string> = string & { readonly [BRAND]: B }'},
        ],
        'generated_evidence': [generated_evidence['tunnel_inbound_frame_alias'], generated_evidence['cua_application_id_alias'], generated_evidence['branded_alias'], generated_evidence['browser_mcp_config_alias'], generated_evidence['browser_session_error_code_alias']],
        'impact': 'Discriminated wire unions become concatenated nonexistent type names, and compile-time brands/intersections become meaningless aliases.',
        'recommendation': 'Introduce an explicit type-conversion semantics layer for unions, intersections, typeof indexed access, branded newtypes and discriminated serde tags.',
    },
    {
        'id': 'async-promise-stream-flattening',
        'severity': 'critical',
        'category': 'semantic-conversion-risk',
        'count': promise_top_total + interface_method_promise_count,
        'metrics': {'top_level_promise_returning_functions': promise_top_total, 'nonasync_promise_returning_functions': len(promise_nonasync), 'interface_method_promise_returns': interface_method_promise_count, 'async_generator_constructs': len(async_generator_hits), 'async_generator_files': len({x['path'] for x in async_generator_hits}), 'async_cancellation_pattern_lines': semantic_scan['async_streams_cancellation']['matching_lines']},
        'pipeline_evidence': ['rust/tools/ts2rust-skeleton.mjs:49 unwraps Promise<T> to T for every context', 'rust/tools/ts2rust-skeleton.mjs:104 marks only declarations already carrying async as async fn'],
        'source_evidence': [
            {'path': 'packages/experimental/api-speech-to-text/src/index.ts', 'line': 54, 'text': 'async *follow(signal: AbortSignal): AsyncIterable<SpeechCatalog> {'},
            {'path': 'packages/experimental/client-ui-forge/src/lenses.ts', 'line': 89, 'text': 'async *follow(signal: AbortSignal): AsyncIterable<readonly ForgeRegisteredLens[]> {'},
            {'path': 'packages/experimental/browser-use-runtime/src/index.ts', 'line': 117, 'text': 'run<R>(agent: Agent, signal: AbortSignal, operation: (resource: T, signal: AbortSignal) => Promise<R>): Promise<R> {'},
        ] + promise_nonasync[:5],
        'impact': 'Futures, cancellation signals, queued operations and AsyncIterable streams become synchronous-looking values or disappear entirely.',
        'recommendation': 'Model Promise as a future only where appropriate, never unwrap non-async returns silently, and map AsyncIterable/async generators to explicit Rust stream traits with cancellation semantics.',
    },
    {
        'id': 'parameter-shape-distortion',
        'severity': 'high',
        'category': 'skeleton-rendering-gap',
        'count': len(destructured_params),
        'metrics': {'destructured_parameters': len(destructured_params), 'files': len({x['path'] for x in destructured_params}), **dict(param_stats)},
        'pipeline_evidence': ['rust/tools/ts2rust-skeleton.mjs:102 snake-cases parameter name text without understanding object/array binding, defaults, optionality or rest syntax'],
        'source_evidence': destructured_params[:10],
        'impact': 'React/UI component props and hook options become single invalidly-named scalar parameters; defaults and optional arguments are lost.',
        'recommendation': 'Render destructured parameters as typed structs and preserve optional/default/variadic metadata in parameter models.',
    },
    {
        'id': 'exports-module-augmentation-unstructured',
        'severity': 'high',
        'category': 'extractor-coverage-gap',
        'count': decl_kind['ExportDeclaration'] + decl_kind['ExportAssignment'] + decl_kind['ModuleDeclaration'],
        'metrics': {'export_declarations': decl_kind['ExportDeclaration'], 'export_assignments': decl_kind['ExportAssignment'], 'module_declarations': decl_kind['ModuleDeclaration']},
        'pipeline_evidence': ['rust/tools/ts2rust-extract.mjs:123-124 stores module bodies as opaque text', 'rust/tools/ts2rust-extract.mjs:127 records declaration.name or kind, so variable and re-export inventories are ambiguous'],
        'source_evidence': [
            {'path': 'packages/experimental/api-speech-to-text/src/index.ts', 'line': 10, 'text': "export type * from './types.ts'"},
            {'path': 'packages/experimental/api-speech-to-text/src/index.ts', 'line': 12, 'text': "declare module '@deepseek-ai/cordis' {"},
            {'path': 'packages/experimental/api-speech-to-text/src/types.ts', 'line': 5, 'text': "declare module '@deepseek-ai/dsh-typert-protocol' {"},
        ],
        'impact': 'Public API surface, service injection typing and wire error-detail augmentation cannot be reconstructed mechanically.',
        'recommendation': 'Parse export clauses/re-exports and module augmentation members structurally, including default exports and type-only exports.',
    },
    {
        'id': 'single-file-name-collisions',
        'severity': 'high',
        'category': 'skeleton-rendering-gap',
        'count': aggregate['type_name_collisions']['extra_duplicate_declarations'] + aggregate['function_name_collisions']['extra_duplicate_declarations'],
        'metrics': {'types': aggregate['type_name_collisions'], 'functions': aggregate['function_name_collisions']},
        'pipeline_evidence': ['rust/tools/ts2rust-skeleton.mjs:114-127 concatenates every lane declaration into one types.generated.rs and one functions.generated.rs without module/package namespacing'],
        'source_evidence': [{'path': 'multiple packages', 'line': None, 'text': "Config renders 17 times; apply renders 25 times"}],
        'impact': 'Even mechanically valid translations cannot compile as one Rust target and obscure package/crate ownership.',
        'recommendation': 'Emit per-package/per-source modules with stable paths or a manifest mapping rather than one lane-global file.',
    },
    {
        'id': 'jsx-map-missing-style-and-assets',
        'severity': 'high',
        'category': 'rendering-gap',
        'count': aggregate['jsx_roots'],
        'metrics': {'jsx_roots': aggregate['jsx_roots'], 'tsx_files': aggregate['tsx_files'], 'css_files_excluded': missing_exts['.css'], 'css_lines_excluded': sum(x['lines'] for x in missing_file_details if x['extension'] == '.css'), 'css_bytes_excluded': sum(x['bytes'] for x in missing_file_details if x['extension'] == '.css')},
        'pipeline_evidence': ['rust/tools/ts2rust-skeleton.mjs:123-126 serializes JSX trees as JSON comments only', 'rust/tools/TS2RUST.md:16 requires exact CSS/locale/assets even though CSS inputs are filtered out at ts2rust_bundle.py:50'],
        'source_evidence': [{'path': 'packages/experimental/client-ui-forge/src/client/Forge.module.css', 'line': None, 'text': '10,757 bytes excluded'}, {'path': 'packages/experimental/timeline/src/client/timeline.css', 'line': None, 'text': '42,175 bytes excluded'}],
        'impact': 'GPUI ports receive tree shape but lack exact layout, color, class-state and asset behavior needed for visual parity.',
        'recommendation': 'Bundle CSS/locale/asset files as first-class render oracles and connect JSX className usage to exact style rules.',
    },
    {
        'id': 'oracle-evidence-uneven',
        'severity': 'medium',
        'category': 'missing-test-oracle-evidence',
        'count': oracle_totals['packages_without_executable_spec_or_e2e'],
        'metrics': oracle_totals,
        'pipeline_evidence': ['rust/tools/TS2RUST.md:17 requires behavior fixtures, but the pipeline does not collect or score test evidence'],
        'source_evidence': [{'path': r['package'], 'line': None, 'text': 'no executable spec/e2e oracle found by validation scan'} for r in rows if r['executable_spec_or_e2e_files'] == 0],
        'impact': 'Seven assigned packages have no direct executable oracle in the TypeScript checkout; 560 executable oracle files (543 TypeScript/JavaScript spec/e2e plus 17 Python native tests) elsewhere must be selected deliberately rather than assumed sufficient.',
        'recommendation': 'Create a lane fixture matrix keyed by package and behavior category before implementation, including explicit gaps for the seven oracle-less packages.',
    },
]

# Semantic risk register: concrete, source-tied and compact.
risk_register = [
    {
        'id': 'R1-branded-opaque-identity',
        'severity': 'critical',
        'paths': ['packages/util/brand/src/index.ts:15-21', 'packages/experimental/cua/src/application-types.ts:2-5', 'packages/experimental/cua/src/application-access.ts:14-17'],
        'risk': 'TypeScript brands are compile-time intersections over strings/numbers, while zod transforms validate and then cast values. The skeleton turns Branded into meaningless concatenated aliases, so cross-boundary identifiers can lose admission invariants.',
        'required_conversion': 'Use Rust newtypes or validated string types with serde transparent representation plus constructors/parsers preserving digest/shape checks.',
        'oracle': 'packages/util/brand/tests/brand.spec.ts; packages/experimental/cua/tests/access.spec.ts',
    },
    {
        'id': 'R2-wire-discriminated-unions',
        'severity': 'critical',
        'paths': ['packages/experimental/webworker-runtime/src/transport/frames.ts:58-66', 'packages/experimental/webworker-runtime/src/transport/frames.ts:144-155', 'packages/experimental/webworker-runtime/src/transport/frames.ts:161-207'],
        'risk': 'postMessage frames are discriminated object unions with byte/stream payload variants and manual hostile-input validation. Concatenated aliases cannot represent them and serde defaults would not reproduce validation errors or header normalization.',
        'required_conversion': 'Internally/adjacently tagged Rust enums plus explicit validation at the worker boundary; preserve ArrayBuffer/Blob/stream distinctions as byte/stream channel types.',
        'oracle': 'packages/experimental/webworker-runtime/tests/protocol.spec.ts and transport/frame-focused specs listed in oracle-fixture-plan.json',
    },
    {
        'id': 'R3-async-streams-and-cancellation',
        'severity': 'critical',
        'paths': ['packages/experimental/api-speech-to-text/src/index.ts:53-56', 'packages/experimental/client-ui-forge/src/lenses.ts:89-105', 'packages/experimental/browser-use-runtime/src/index.ts:99-160'],
        'risk': 'Async generators, AbortSignal composition, Promise queues, Promise.withResolvers and allSettled encode exact stream completion/cancellation/disposal order. rustType unwraps Promise and has no stream abstraction.',
        'required_conversion': 'Use explicit async stream types, cancellation tokens, owned task queues and settlement witnesses; do not model these as synchronous Vec/Option values.',
        'oracle': 'packages/experimental/browser-use-runtime/tests/*.spec.ts; client-ui-forge lens/state specs',
    },
    {
        'id': 'R4-class-lifecycle-and-plugin-effects',
        'severity': 'critical',
        'paths': ['packages/experimental/cua/src/application-access.ts:41-63', 'packages/experimental/cua/src/application-access.ts:88-107', 'packages/experimental/browser-use-runtime/src/index.ts:70-211'],
        'risk': 'Constructors register ctx.effect disposal; classes own maps/sets/abort controllers and asynchronous quiescence. Skeletons omit classes entirely, deleting these lifecycle effects rather than mistranslating them.',
        'required_conversion': 'Translate ownership into explicit Rust structs with Drop/async close equivalents, registration disposers and tests proving no orphan work.',
        'oracle': 'dispose/cancellation/lifecycle specs in browser-use-runtime, cua, inspector and liveshare',
    },
    {
        'id': 'R5-remote-decorators-and-module-augmentation',
        'severity': 'critical',
        'paths': ['packages/experimental/api-speech-to-text/src/index.ts:12-17', 'packages/experimental/api-speech-to-text/src/index.ts:43-56', 'packages/experimental/api-speech-to-text/src/index.ts:88-109'],
        'risk': '@Remote exposure and stream mode are annotations, while declare module augments Context and RemoteErrorDetailsMap. Decorators and augmentation structure are not represented in the IR, so wire-visible methods and typed errors can vanish.',
        'required_conversion': 'Represent remote service registration explicitly in Rust wiring and wire error enums/details, independent of TypeScript decorator/module-merge syntax.',
        'oracle': 'packages/experimental/api-speech-to-text/tests/controller.spec.ts and loader/composition tests',
    },
    {
        'id': 'R6-zod-runtime-validation-and-serde-shape',
        'severity': 'high',
        'paths': ['packages/experimental/cua/src/application-access.ts:14-17', 'packages/experimental/api-speech-to-text/src/index.ts:30-33', 'packages/experimental/webworker-runtime/src/transport/frames.ts:161-207'],
        'risk': 'Runtime schemas perform min/default/regex/transform validation; serde derive is shape translation only. Zod schema constants are variable initializers omitted from skeletons.',
        'required_conversion': 'Separate validated request/spec types from raw serde wire types; implement defaults/ranges/canonicalization exactly.',
        'oracle': 'provider/config/body/protocol validation specs identified in oracle-fixture-plan.json',
    },
    {
        'id': 'R7-process-and-worker-boundaries',
        'severity': 'high',
        'paths': ['packages/test-support/session-snapshot/src/launcher.ts:1-20', 'packages/experimental/speech-to-text-sensevoice/src/worker.ts', 'packages/experimental/cua-macos/native/build_app.py'],
        'risk': 'Lane behavior crosses child processes, workers, postMessage, native helpers and JSON-RPC stdio. TypeScript process ownership and teardown do not map mechanically to Rust async tasks.',
        'required_conversion': 'Model process ownership, stdio framing, cancellation and teardown as explicit Rust runtime resources; carry native helper assets rather than dropping them.',
        'oracle': 'session-snapshot launcher/suite fixtures, speech-to-text worker tests, cua-macos protocol/e2e tests',
    },
    {
        'id': 'R8-persistence-and-session-fixture-formats',
        'severity': 'high',
        'paths': ['packages/test-support/session-snapshot/src/session-files.ts:1-38', 'packages/test-support/session-snapshot/src/identity.ts:1-29', 'packages/test-support/session-snapshot/src/workspace.ts:1-35'],
        'risk': 'Recorded sessions use canonical jsonl generation filenames, deterministic redaction, binary/text/symlink workspace representation and trailing newline behavior. Type aliases and object shapes alone do not preserve these invariants.',
        'required_conversion': 'Implement exact canonicalization/redaction and golden-file behavior before relying on Rust snapshot output.',
        'oracle': 'packages/test-support/session-snapshot/tests/manifest.spec.ts, storage-policy.spec.ts, normalize.spec.ts and fixtures/suite/*',
    },
    {
        'id': 'R9-jsx-render-localization-assets',
        'severity': 'high',
        'paths': ['packages/experimental/client-ui-forge/src/client/Forge.module.css', 'packages/experimental/timeline/src/client/timeline.css', 'packages/experimental/client-ui-voice-input/src/client/VoiceInput.module.css'],
        'risk': '194 JSX roots preserve tree shape/props, but 29 CSS files (including 42,175-byte timeline.css) are absent. Localization copy is routed through typed dictionaries and cannot be recreated from JSX text alone.',
        'required_conversion': 'Port render structure, style rules, class-state mapping and locale keys together; add visual/behavioral tests per component.',
        'oracle': '*.client.spec.tsx and locales.client.spec.ts files in client-ui packages',
    },
    {
        'id': 'R10-error-typing-and-aggregation',
        'severity': 'high',
        'paths': ['packages/experimental/api-speech-to-text/src/index.ts:93-109', 'packages/experimental/cua/src/application-access.ts:101-107', 'packages/experimental/client-ui-forge/src/lenses.ts:12-19'],
        'risk': 'RemoteError codes/details, named Error subclasses, cause chains and AggregateError cleanup semantics are user/wire-visible. serde_json::Value or anyhow-style erasure would lose exact behavior.',
        'required_conversion': 'Define coded error enums/structs and preserve aggregation/cause behavior at each boundary.',
        'oracle': 'controller/provider error-path specs and cleanup/disposal specs',
    },
]

# Oracle fixture plan.
fixture_plan = {
    'schema': 'dsh-vm3-oracle-fixture-plan-v1',
    'lane': LANE,
    'policy': 'Paths are compact references into the TypeScript oracle checkout; do not copy large fixtures into migration artifacts.',
    'totals': oracle_totals,
    'packages_without_direct_executable_oracle': [r['package'] for r in rows if r['executable_spec_or_e2e_files'] == 0],
    'per_package': [{
        'package': r['package'],
        'crate': r['crate'],
        'target_scope': r['target_scope'],
        'oracle_test_files': r['oracle_test_files'],
        'executable_spec_or_e2e_files': r['executable_spec_or_e2e_files'],
        'executable_ts_js_spec_or_e2e_files': r['executable_ts_js_spec_or_e2e_files'],
        'executable_python_test_or_e2e_files': r['executable_python_test_or_e2e_files'],
        'fixture_or_snapshot_files': r['fixture_or_snapshot_files'],
        'compact_reusable_evidence': r['compact_reusable_evidence'],
    } for r in rows],
    'priority_crosscutting_fixtures': [
        {'category': 'wire protocol validation', 'paths': ['packages/experimental/webworker-runtime/tests/protocol.spec.ts', 'packages/experimental/liveshare-protocol/tests/protocol-frames.spec.ts']},
        {'category': 'async resource lifecycle', 'paths': ['packages/experimental/browser-use-runtime/tests/mcp.spec.ts', 'packages/experimental/browser-use-runtime/tests/shared-host-runtimes.spec.ts']},
        {'category': 'persistence/snapshot determinism', 'paths': ['packages/test-support/session-snapshot/tests/manifest.spec.ts', 'packages/test-support/session-snapshot/tests/normalize.spec.ts', 'packages/test-support/session-snapshot/tests/storage-policy.spec.ts']},
        {'category': 'UI localization/render behavior', 'paths': ['packages/experimental/timeline/tests/locales.client.spec.ts', 'packages/experimental/client-ui-voice-input/tests/setup-prompt.client.spec.tsx']},
        {'category': 'process/native boundary', 'paths': ['packages/experimental/cua-macos/native/tests/protocol_e2e.py', 'packages/experimental/speech-to-text-sensevoice/tests/provider.spec.ts']},
    ],
}

# conversion-quality.json
quality = {
    'schema': 'dsh-vm3-conversion-quality-v1',
    'generated_by': 'analyze_conversion.py',
    'aggregate': aggregate,
    'assignment_extensions': dict(source_exts),
    'missing_input_extensions': dict(missing_exts),
    'missing_inputs': missing_file_details,
    'extra_pipeline_files': extra,
    'ir_declaration_kinds': dict(decl_kind),
    'exported_ir_declaration_kinds': dict(exported_decl_kind),
    'interface_member_kinds': dict(member_counts['interface']),
    'class_member_kinds': dict(member_counts['class']),
    'semantic_scan': semantic_scan,
    'decorator_examples': decorator_hits[:20],
    'async_generator_examples': async_generator_hits[:20],
    'nonasync_promise_examples': promise_nonasync[:20],
    'destructured_parameter_examples': destructured_params[:20],
    'generated_type_evidence': generated_evidence,
    'parse_probe': {k: parse_probe[k] for k in ('fileCount', 'filesWithDiagnostics', 'diagnosticCount') if k in parse_probe},
    'per_package': rows,
}

# Write machine artifacts.
(ARTIFACT / 'conversion-quality.json').write_text(json.dumps(quality, indent=2) + '\n')
(ARTIFACT / 'unhandled-constructs.json').write_text(json.dumps({'schema': 'dsh-vm3-unhandled-constructs-v1', 'lane': LANE, 'baseline': aggregate['baseline'], 'constructs': unhandled}, indent=2) + '\n')
(ARTIFACT / 'oracle-fixture-plan.json').write_text(json.dumps(fixture_plan, indent=2) + '\n')

csv_fields = ['package','crate','target_scope','lane_loc','assigned_files','extracted_files','missing_files','file_coverage_pct','assigned_lines','extracted_lines','missing_lines','line_coverage_pct','assigned_bytes','extracted_bytes','missing_bytes','byte_coverage_pct','imports','ir_export_entries','interfaces','enums','type_aliases','functions_extracted','rendered_functions','classes','class_methods','constructors','class_properties','get_accessors','variable_statements','variables','interface_property_signatures','interface_method_signatures','interface_call_signatures','interface_index_signatures','export_declarations','export_assignments','module_declarations','jsx_roots','parse_diagnostics','extraction_failures','oracle_test_files','executable_spec_or_e2e_files','executable_ts_js_spec_or_e2e_files','executable_python_test_or_e2e_files','fixture_or_snapshot_files']
with (ARTIFACT / 'crate-unit-coverage.csv').open('w', newline='') as fh:
    writer = csv.DictWriter(fh, fieldnames=csv_fields)
    writer.writeheader()
    for r in rows:
        writer.writerow({k: r[k] for k in csv_fields})

# Markdown artifacts.
def pct(x):
    return f'{x:.2f}%'

top_missing = sorted(rows, key=lambda r: (-r['missing_lines'], r['package']))[:10]
low_fn_render = sorted(rows, key=lambda r: (r['rendered_functions'] / r['functions_extracted'] if r['functions_extracted'] else 1, r['package']))[:10]
no_oracles = [r['package'] for r in rows if r['executable_spec_or_e2e_files'] == 0]

readme = f"""# TS2RUST conversion-quality report — lane `experimental-a`

Validation baseline: rewrite checkout `{BASELINE}` (`gpui-rust-rewrite` current baseline); lane definition starts at `rust/migration/lanes.json:2395`. The exact pipeline command was:

```sh
cd /Users/devin/repos/deepseek-harness-gpui
{COMMAND}
```

The command completed successfully. No implementation scope was edited. Full generated IR/skeletons were analyzed only under `/tmp` and are not reproduced here.

## Headline result

The deterministic bundle is useful as a navigation and transcription aid, but it is **not yet a reliable conversion pipeline** for this lane. It received only **421/451 assigned files ({aggregate['file_coverage_pct']:.2f}%)**. By exact newline-counted source size it covered **{aggregate['extracted_lines']:,}/{aggregate['assigned_lines']:,} lines ({aggregate['line_coverage_pct']:.2f}%)** and **{aggregate['extracted_bytes']:,}/{aggregate['assigned_bytes']:,} bytes ({aggregate['byte_coverage_pct']:.2f}%)**. The 30 omitted inputs are 29 CSS files plus `packages/experimental/cua-macos/native/build_app.py`; they total **{aggregate['missing_lines']:,} lines / {aggregate['missing_bytes']:,} bytes**. The cause is the extension filter at `rust/tools/ts2rust_bundle.py:50`.

The IR itself has no parse failures in this run: the validation probe reproduced extractor parsing for 421/421 files with **0 syntax diagnostics**. The pipeline does not record those diagnostics itself. Extraction captured **642 interfaces, 316 type aliases, 1,403 top-level functions, 136 classes, 739 variable declarations and 194 JSX roots**. However, the Rust skeleton rendered only those 1,403 top-level function signatures (all with `todo!()` bodies) and data-oriented type items. It rendered **0/136 classes**, including **875 methods, 110 constructors, 571 properties and 17 getters**, and **0/739 variable declarations**. It also omitted **239 interface method signatures, 9 call signatures and 1 index signature**.

## Exact inventory

| Metric | Count |
|---|---:|
| Assigned packages / target rows | {len(rows)} |
| Assigned files | {len(assigned)} |
| Files in bundle manifest / IR / skeleton index | {len(manifest_files)} / {len(ir_files)} / {len(index['sources'])} |
| Missing assigned inputs | {len(missing)} |
| Imports / IR export entries | {aggregate['imports']} / {aggregate['ir_export_entries']} |
| Interfaces / aliases / enums | 642 / 316 / 0 |
| Functions extracted / rendered | 1,403 / {aggregate['functions_rendered']} |
| Classes extracted / rendered | 136 / 0 |
| Variable declarations extracted / rendered | 739 / 0 |
| JSX roots | {aggregate['jsx_roots']} across {aggregate['tsx_files']} `.tsx` assigned files |
| Decorator source lines / structured IR metadata | {len(decorator_hits)} / 0 |
| Oracle executable spec/e2e files found | {oracle_totals['executable_spec_or_e2e_files']} across {oracle_totals['packages_with_executable_spec_or_e2e']} packages |

`ir_export_entries` is intentionally labeled as an IR inventory rather than a semantic export count: variable statements record the kind string `FirstStatement`, and 118 `ExportDeclaration` re-export statements are not structurally expanded.

## Highest-impact deterministic gaps

1. **Input coverage gap:** 30 files never reached the extractor because `ts2rust_bundle.py:50` admits only `.ts/.tsx/.js/.mjs`. These are not extraction failures; they are filtered inputs. Largest examples: `packages/experimental/timeline/src/client/timeline.css` (42,175 bytes), `packages/experimental/client-ui-stats/src/client/stats.module.css` (19,161 bytes), `packages/experimental/client-ui-forge/src/client/Forge.module.css` (10,757 bytes).
2. **Decorator loss:** {len(decorator_hits)} `@Remote` decorator lines in 5 files are absent from structured IR member metadata (though they remain embedded only in raw class text). Example: `packages/experimental/api-speech-to-text/src/index.ts:53` has `@Remote({{ mode: 'stream' }})`, but the extracted `follow` member modifiers are only `AsyncKeyword`.
3. **Variable skeleton mismatch:** TypeScript enum reverse lookup emits `FirstStatement` for variable statements, while `ts2rust-skeleton.mjs:99-106` accepts only `VariableStatement` or `FunctionDeclaration`. Result: all 739 variables, including zod schemas and 65 variables containing arrow/function tokens, have no skeleton.
4. **Class behavior absent:** `ts2rust-extract.mjs:119-120` preserves class members, but `ts2rust-skeleton.mjs:116-121` has no class rendering branch. This deletes lifecycle/disposal and service behavior from the mechanical starting point.
5. **Type-semantics corruption:** 174 aliases contain unions and 43 contain intersections. Generated examples include `pub type TunnelInboundFrame = TunnelInitFrameTunnelRequestFrame...` and `pub type CuaApplicationId = Branded;` rather than valid sum/newtype representations. Generics are erased: 8 interfaces, 10 aliases, 9 classes and 31 top-level functions have type parameters in source but no generic parameter data in IR/skeleton.
6. **Namespace collisions:** concatenating the whole lane into two files yields {aggregate['type_name_collisions']['extra_duplicate_declarations']} extra duplicate type declarations and {aggregate['function_name_collisions']['extra_duplicate_declarations']} extra duplicate function declarations. `Config` appears 17 times and `apply` 25 times.
7. **Async semantics flattened:** `rustType` unwraps every `Promise<T>` at `ts2rust-skeleton.mjs:49`; 12 non-async top-level functions return promises and 118 interface method signatures return promises. {aggregate['async_generator_constructs']} async-generator constructs across {aggregate['async_generator_files']} files and widespread `AsyncIterable`/`AbortSignal` use require explicit stream/cancellation design.

## Package coverage outliers

Largest missing-input line counts:

| Package | Missing files | Missing lines | Extracted/assigned lines |
|---|---:|---:|---:|
"""
for r in top_missing:
    if r['missing_files']:
        readme += f"| `{r['package']}` | {r['missing_files']} | {r['missing_lines']:,} | {r['extracted_lines']:,}/{r['assigned_lines']:,} |\n"
readme += f"""

Packages without a direct executable TypeScript/Python spec/e2e oracle in the oracle checkout: {', '.join('`'+x+'`' for x in no_oracles)}. These are mostly bundle/composition packages, but the gap must be explicit in implementation planning.

## Interpretation by evidence class

- **Extractor coverage gaps:** filtered CSS/Python inputs, decorators, structured re-export/default-export details, method-signature parameters, type parameters and parse diagnostics/operator metadata.
- **Skeleton/rendering gaps:** classes, variables/constants/schemas, interface callables, destructured parameters, default/optional/rest parameter semantics, per-package namespacing and asset-aware JSX mapping.
- **Semantic conversion risks:** branded/opaque types, discriminated wire unions, zod validation versus serde shape, async streams/cancellation, class disposal/effects, coded errors, process/worker boundaries, persistence formats, localization and exact CSS.
- **Missing test/oracle evidence:** 560 executable oracle files exist (543 TypeScript/JavaScript spec/e2e plus 17 Python native tests), but they are unevenly distributed and the pipeline does not collect them. Seven packages have no direct executable oracle.

See `unhandled-constructs.json` for severity-ranked exact counts and evidence, `semantic-conversion-risks.md` for the concrete risk register, `crate-unit-coverage.csv` for per-package/target-scope rows, and `oracle-fixture-plan.json` for compact oracle references.
"""
(ARTIFACT / 'README.md').write_text(readme)

risks_md = '# Semantic conversion risks — lane `experimental-a`\n\n'
risks_md += 'These risks remain even when extraction succeeds because TypeScript/React semantics do not map one-to-one to Rust/GPUI. Counts from the validation scan are included where useful; exact pipeline gaps are in `unhandled-constructs.json`.\n\n'
for risk in risk_register:
    risks_md += f"## {risk['id']} — {risk['severity']}\n\n"
    risks_md += f"- **Source evidence:** {'; '.join('`'+p+'`' for p in risk['paths'])}\n"
    risks_md += f"- **Risk:** {risk['risk']}\n"
    risks_md += f"- **Required conversion:** {risk['required_conversion']}\n"
    risks_md += f"- **Oracle evidence:** {risk['oracle']}\n\n"
risks_md += '## Pattern-scan totals\n\n| Category | Matching lines | Files |\n|---|---:|---:|\n'
for k, v in semantic_scan.items():
    risks_md += f"| `{k}` | {v['matching_lines']} | {v['files']} |\n"
risks_md += '\nThe scan counts matching source lines in the 421 extracted files and is a triage signal, not a proof of completeness.\n'
(ARTIFACT / 'semantic-conversion-risks.md').write_text(risks_md)

structured = {
    'lane': 'pipeline-conversion-experimental-a',
    'status': 'complete-with-gaps',
    'summary': 'experimental-a bundle completed for 421/451 files, but deterministic conversion quality is incomplete: 30 CSS/Python inputs filtered; 0 parse diagnostics; 1,403/1,403 extracted top-level functions rendered as todo skeletons while 136 classes, 739 variables, 875 class methods and 76 decorators are unrendered/unrepresented; type mapping corrupts unions/intersections/brands/generics and flattens async semantics.',
    'artifacts': [str(ARTIFACT / x) for x in ['README.md','conversion-quality.json','crate-unit-coverage.csv','unhandled-constructs.json','semantic-conversion-risks.md','oracle-fixture-plan.json','pipeline-strengthening-proposals.md','structured-output.json','analyze_conversion.py','parse_probe.mjs','parse-diagnostics.json']],
    'critical_findings': 'Pipeline output is a useful navigation aid but unsafe as a conversion contract: file coverage 93.35%, line coverage 94.89%; class/variable/interface-callable skeleton coverage is effectively 0%; generated type aliases for TunnelInboundFrame, BrowserMcpConfig, CuaApplicationId and Branded are invalid or semantically wrong; decorators and module augmentation are missing; oracle evidence exists but is uneven (560 executable oracle files: 543 TS/JS spec/e2e plus 17 Python native tests; 7 packages without direct executable oracle).',
}
(ARTIFACT / 'structured-output.json').write_text(json.dumps(structured, indent=2) + '\n')

print(json.dumps({'status': 'ok', 'rows': len(rows), 'aggregate_files': [len(assigned), len(ir_files)], 'artifacts': sorted(p.name for p in ARTIFACT.iterdir())}, indent=2))
