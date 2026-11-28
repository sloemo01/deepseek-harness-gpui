#!/usr/bin/env python3
"""Objective TS2RUST conversion-quality analyzer for lane plugin-apps-shell.

Reads only the TypeScript oracle checkout, rewrite pipeline metadata, and generated
bundle under /tmp. Writes compact final artifacts beside this script.
"""
import csv
import json
import os
import re
import subprocess
from collections import Counter, defaultdict
from pathlib import Path

ARTIFACT_DIR = Path(__file__).resolve().parent
REWRITE = Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
TMP = Path('/tmp/ts2rust-validation-plugin-apps-shell')
LANE = 'plugin-apps-shell'
SUPPORTED_SUFFIXES = ('.ts', '.tsx', '.js', '.mjs')
COMMAND = ('python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json '
           '--lane plugin-apps-shell --repo-root /Users/devin/repos/deepseek-harness '
           '--tools-root /Users/devin/repos/deepseek-harness-gpui '
           '--out /tmp/ts2rust-validation-plugin-apps-shell')


def load_json(path):
    with open(path, encoding='utf-8') as handle:
        return json.load(handle)


def physical_lines(path):
    with open(path, 'rb') as handle:
        data = handle.read()
    if not data:
        return 0
    return len(data.splitlines())


def pct(num, den):
    return round((num / den) * 100, 2) if den else None


def source_line(path, needle):
    try:
        with open(ORACLE / path, encoding='utf-8') as handle:
            for number, line in enumerate(handle, 1):
                if needle in line:
                    return number, line.strip()
    except OSError:
        pass
    return None, None


def excerpt(path, start_line, radius=2, max_chars=900):
    lines = Path(path).read_text(encoding='utf-8').splitlines()
    lo = max(1, start_line - radius)
    hi = min(len(lines), start_line + radius)
    body = '\n'.join(f'{number}: {lines[number - 1]}' for number in range(lo, hi + 1))
    return body[:max_chars]


def is_test_file(relative):
    name = relative.rsplit('/', 1)[-1]
    return bool(re.search(r'(^test_.*\.py$|_test\.py$|\.(spec|test|e2e)\.(ts|tsx|js|mjs)$)', name))


def count_tests_and_fixtures(package_root):
    base = ORACLE / package_root
    tests, fixtures = [], []
    if not base.is_dir():
        return tests, fixtures
    for dirpath, dirnames, filenames in os.walk(base):
        dirnames[:] = [x for x in dirnames if x not in {'node_modules', 'lib', 'dist', '.git'}]
        for filename in filenames:
            rel = str(Path(dirpath, filename).relative_to(ORACLE))
            lower = rel.lower()
            if '/tests/' not in lower:
                continue
            if '/tests/expected/' in lower or '/tests/fixtures/' in lower:
                fixtures.append(rel)
            elif is_test_file(filename):
                tests.append(rel)
    return sorted(tests), sorted(fixtures)


def main():
    lanes = load_json(REWRITE / 'rust/migration/lanes.json')
    lane = next(x for x in lanes['lanes'] if x['lane'] == LANE)
    manifest = load_json(TMP / 'bundle-manifest.json')
    ir = load_json(TMP / 'ts2rust-ir.json')
    skeleton_index = load_json(TMP / 'skeleton-index.json')
    parse_path = Path('/tmp/ts2rust-parse-diagnostics.json')
    if not parse_path.exists():
        subprocess.run(['node', str(ARTIFACT_DIR / 'validate_parse.mjs'), str(ORACLE), str(TMP / 'bundle-manifest.json'), str(parse_path)], check=True)
    parse = load_json(parse_path)
    function_inventory_path = Path('/tmp/ts2rust-function-inventory.json')
    if not function_inventory_path.exists():
        subprocess.run(['node', str(ARTIFACT_DIR / 'validate_function_inventory.mjs'), str(ORACLE), str(TMP / 'bundle-manifest.json'), str(function_inventory_path)], check=True)
    function_inventory = load_json(function_inventory_path)
    function_inventory_by_file = {x['path']: x for x in function_inventory['files']}
    revision = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=REWRITE, text=True).strip()

    manifest_files = set(manifest['files'])
    ir_files = {x['path']: x for x in ir['files']}
    types_text = (TMP / 'types.generated.rs').read_text(encoding='utf-8')
    functions_text = (TMP / 'functions.generated.rs').read_text(encoding='utf-8')
    jsxmap_text = (TMP / 'components.generated.jsxmap').read_text(encoding='utf-8')

    assigned = []
    for package in lane['packages']:
        for file in package['files']:
            assigned.append({'package': package, 'file': file})

    def scan_semantics():
        patterns = {
            'branded_opaque_types': re.compile(r'\b(?:Branded\s*<|brandString\s*<|unique\s+symbol|declare\s+const)\b'),
            'async_streams_generators': re.compile(r'\b(?:AsyncIterable|AsyncIterator|AsyncGenerator|async\s+function\s*\*|function\s*\*|yield\b)'),
            'class_lifecycle_disposal': re.compile(r'\b(?:dispose\s*\(|\.dispose\b|Symbol\.dispose|AbortController|using\s+\w+)'),
            'plugin_registration_effects': re.compile(r'\b(?:ctx\.effect|ctx\.plugin|ctx\.inject|ctx\.on|scope\.effect|\.register\s*\()'),
            'error_typing': re.compile(r'\b(?:HarnessError|RemoteError|extends\s+Error|instanceof\s+Error|AggregateError|throw\s+new)'),
            'event_maps_and_events': re.compile(r'\b(?:EventMap|interface\s+Events\b|ctx\.emit|ctx\.on|\.emit\s*\(|addEventListener\s*\()'),
            'persistence_formats': re.compile(r'\b(?:SCHEMA_VERSION|FORMAT_VERSION|JSON\.stringify|JSON\.parse|writeFileAtomic|writeFileSync|readFileSync|localStorage)\b'),
            'localization_assets': re.compile(r'\b(?:locale|messages|assets/|\.css|\.svg)\b', re.IGNORECASE),
            'process_wire_boundaries': re.compile(r'\b(?:child_process|spawn\s*\(|execFile|fork\s*\(|Worker\s*\(|ipcMain|ipcRenderer|WebSocket|fetch\s*\(|process\.env|JSON-RPC|jsonrpc)\b'),
            'react_render_behavior': re.compile(r'\b(?:useState|useEffect|useLayoutEffect|useRef|createRoot|render\s*\()'),
        }
        results = {}
        for category, regex in patterns.items():
            hits = 0
            files = set()
            examples = []
            by_package = Counter()
            for entry in assigned:
                file = entry['file']
                try:
                    lines = (ORACLE / file).read_text(encoding='utf-8').splitlines()
                except OSError:
                    continue
                local = [(i, line.strip()[:180]) for i, line in enumerate(lines, 1) if regex.search(line)]
                if not local:
                    continue
                hits += len(local)
                files.add(file)
                by_package[entry['package']['source']] += len(local)
                for line_number, text in local:
                    if len(examples) < 5:
                        examples.append({'path': file, 'line': line_number, 'text': text})
            results[category] = {
                'lexical_hits': hits,
                'files': len(files),
                'examples': examples,
                'hits_by_package': dict(sorted(by_package.items())),
            }
        return results

    semantics = scan_semantics()

    def targeted_scan(regex_text, multiline=False):
        regex = re.compile(regex_text, re.MULTILINE if multiline else 0)
        hits = 0
        files = set()
        for entry in assigned:
            try:
                source = (ORACLE / entry['file']).read_text(encoding='utf-8')
            except OSError:
                continue
            found = regex.findall(source)
            if found:
                hits += len(found)
                files.add(entry['file'])
        return {'lexical_hits': hits, 'files': len(files)}

    targeted_semantic_counts = {
        'branded_type_references': targeted_scan(r'\bBranded\s*<'),
        'brand_string_calls': targeted_scan(r'\bbrandString\s*<'),
        'unique_symbol_declarations': targeted_scan(r'\bunique\s+symbol\b'),
        'plugin_registration_effect_calls': targeted_scan(r'\b(?:ctx\.effect|ctx\.plugin|ctx\.inject|scope\.effect|\.register\s*\()'),
        'ctx_emit_calls': targeted_scan(r'\bctx\.emit\s*\('),
        'ctx_on_calls': targeted_scan(r'\bctx\.on\s*\('),
        'remote_decorators': targeted_scan(r'^\s*@Remote\b', multiline=True),
        'inject_decorators': targeted_scan(r'^\s*@Inject\b', multiline=True),
    }

    package_rows = []
    global_counter = Counter()
    declaration_kinds = Counter()
    interface_member_kinds = Counter()
    class_member_kinds = Counter()
    class_modifier_kinds = Counter()
    param_stats = Counter()
    alias_shape = Counter()
    generic_stats = Counter()
    jsx_files = []
    files_with_no_declarations = []

    for package in lane['packages']:
        files = package['files']
        supported = [x for x in files if x.endswith(SUPPORTED_SUFFIXES)]
        unsupported = [x for x in files if not x.endswith(SUPPORTED_SUFFIXES)]
        extracted = [x for x in files if x in ir_files]
        missing_supported = [x for x in supported if x not in ir_files]
        missing_unsupported = [x for x in unsupported if x not in ir_files]
        all_lines = sum(physical_lines(ORACLE / x) for x in files)
        all_bytes = sum(os.path.getsize(ORACLE / x) for x in files)
        extracted_lines = sum(physical_lines(ORACLE / x) for x in extracted)
        extracted_bytes = sum(os.path.getsize(ORACLE / x) for x in extracted)
        unsupported_lines = sum(physical_lines(ORACLE / x) for x in unsupported)
        unsupported_bytes = sum(os.path.getsize(ORACLE / x) for x in unsupported)
        c = Counter()
        local_kinds = Counter()
        for file in extracted:
            item = ir_files[file]
            if not item['declarations']:
                c['files_with_no_declarations'] += 1
                files_with_no_declarations.append(file)
            c['imports'] += len(item['imports'])
            c['exports'] += len(item['exports'])
            c['jsx_roots'] += len(item.get('jsxRoots', []))
            recursive = function_inventory_by_file.get(file)
            if recursive:
                c['recursive_function_like_constructs'] += recursive['total']
                c['recursive_implementation_function_like'] += recursive['implementationTotal']
            if item.get('jsxRoots'):
                jsx_files.append(file)
            for declaration in item['declarations']:
                kind = declaration['kind']
                local_kinds[kind] += 1
                declaration_kinds[kind] += 1
                if kind == 'InterfaceDeclaration':
                    c['interfaces'] += 1
                    if declaration.get('heritage'):
                        c['interface_heritage'] += 1
                    if re.search(r'interface\s+' + re.escape(declaration.get('name') or '') + r'\s*<', declaration.get('text', '')):
                        c['generic_interfaces'] += 1
                        generic_stats['interfaces'] += 1
                    for member in declaration.get('members', []):
                        interface_member_kinds[member['kind']] += 1
                        if member['kind'] == 'PropertySignature':
                            c['interface_properties'] += 1
                            t = member.get('type') or ''
                            if member.get('optional'):
                                c['optional_properties'] += 1
                            if member.get('readonly'):
                                c['readonly_properties'] += 1
                            if re.search(r'\bnull\b', t):
                                c['null_union_properties'] += 1
                            if re.search(r'\bundefined\b', t):
                                c['undefined_union_properties'] += 1
                            if '=>' in t:
                                c['function_typed_properties'] += 1
                            elif t.startswith('{'):
                                c['inline_object_properties'] += 1
                            elif '|' in t:
                                c['union_properties'] += 1
                        else:
                            c['interface_nonproperty_members'] += 1
                elif kind == 'TypeAliasDeclaration':
                    c['type_aliases'] += 1
                    alias = declaration.get('aliasType') or ''
                    parts = [x.strip() for x in alias.split('|')]
                    literal = len(parts) > 1 and all(re.match(r'^["\'](.*)["\']$', x) for x in parts)
                    complex_alias = bool(re.search(r'\b(Pick|Omit|Required|Partial|Readonly|InstanceType|Extract|Exclude|z\.infer|typeof)\b|\bextends\b|&|=>|\?|\{', alias)) or ('|' in alias and not literal)
                    key = 'literal_union_aliases' if literal else 'complex_aliases' if complex_alias else 'simple_aliases'
                    c[key] += 1
                    alias_shape[key] += 1
                    if re.search(r'type\s+' + re.escape(declaration.get('name') or '') + r'\s*<', declaration.get('text', '')):
                        c['generic_type_aliases'] += 1
                        generic_stats['type_aliases'] += 1
                elif kind == 'EnumDeclaration':
                    c['enums'] += 1
                    c['enum_members'] += len(declaration.get('enumMembers', []))
                    c['enum_members_with_values'] += sum(1 for x in declaration.get('enumMembers', []) if x.get('value') is not None)
                elif kind == 'FunctionDeclaration':
                    c['function_declarations'] += 1
                    if declaration.get('body') is not None:
                        c['function_declarations_with_body'] += 1
                    if declaration.get('async'):
                        c['async_function_declarations'] += 1
                    if re.search(r'function\s*\*', declaration.get('text', '')):
                        c['generator_function_declarations'] += 1
                    if re.search(r'function\s+' + re.escape(declaration.get('name') or '') + r'\s*<', declaration.get('text', '')):
                        c['generic_function_declarations'] += 1
                        generic_stats['functions'] += 1
                    if not declaration.get('returnType'):
                        c['function_missing_return_type'] += 1
                    for param in declaration.get('params', []):
                        if param.get('optional'):
                            c['optional_params'] += 1
                            param_stats['optional'] += 1
                        if param.get('variadic'):
                            c['variadic_params'] += 1
                            param_stats['variadic'] += 1
                        if param.get('default') is not None:
                            c['defaulted_params'] += 1
                            param_stats['defaulted'] += 1
                        if not param.get('type'):
                            c['untyped_params'] += 1
                            param_stats['untyped'] += 1
                        if (param.get('name') or '').startswith(('{', '[')):
                            c['destructured_params'] += 1
                            param_stats['destructured'] += 1
                elif kind == 'ClassDeclaration':
                    c['classes'] += 1
                    if re.search(r'class\s+' + re.escape(declaration.get('name') or '') + r'\s*<', declaration.get('text', '')):
                        c['generic_classes'] += 1
                        generic_stats['classes'] += 1
                    for member in declaration.get('members', []):
                        class_member_kinds[member['kind']] += 1
                        for modifier in member.get('modifiers', []):
                            class_modifier_kinds[modifier] += 1
                        if member['kind'] in {'MethodDeclaration', 'Constructor', 'GetAccessor', 'SetAccessor'}:
                            c['class_callable_members'] += 1
                        if member['kind'] == 'PropertyDeclaration':
                            c['class_properties'] += 1
                elif 'variables' in declaration:
                    c['variable_declarations'] += len(declaration.get('variables', []))
                    for variable in declaration.get('variables', []):
                        initializer = variable.get('initializer') or ''
                        if initializer:
                            c['variable_initializers'] += 1
                        if '=>' in initializer or initializer.startswith(('async function', 'function')):
                            c['arrow_or_function_initializers'] += 1
                elif kind in {'ExpressionStatement', 'IfStatement', 'TryStatement', 'ForOfStatement', 'ForStatement'}:
                    c['top_level_effect_statements'] += 1
                elif kind == 'ExportDeclaration':
                    c['export_declarations'] += 1
                elif kind == 'ExportAssignment':
                    c['export_assignments'] += 1
                elif kind == 'ModuleDeclaration':
                    c['module_declarations'] += 1
        for key, value in c.items():
            global_counter[key] += value
        tests, fixtures = count_tests_and_fixtures(package['source'])
        callable_inventory = c['function_declarations'] + c['arrow_or_function_initializers'] + c['class_callable_members']
        row = {
            'source': package['source'],
            'crate': package['crate'],
            'target': package['target'],
            'target_scope': package['target_scope'],
            'lane_loc': package.get('loc'),
            'assigned_files': len(files),
            'supported_source_files': len(supported),
            'unsupported_assigned_files': len(unsupported),
            'extracted_files': len(extracted),
            'files_with_no_declarations': c['files_with_no_declarations'],
            'missing_supported_files': missing_supported,
            'unsupported_files': unsupported,
            'file_coverage_all_pct': pct(len(extracted), len(files)),
            'file_coverage_supported_pct': pct(len(extracted), len(supported)),
            'source_lines': all_lines,
            'source_bytes': all_bytes,
            'extracted_source_lines_physical': extracted_lines,
            'extracted_source_bytes': extracted_bytes,
            'unsupported_lines': unsupported_lines,
            'unsupported_bytes': unsupported_bytes,
            'imports': c['imports'],
            'exports': c['exports'],
            'interfaces': c['interfaces'],
            'enums': c['enums'],
            'type_aliases': c['type_aliases'],
            'function_declarations': c['function_declarations'],
            'function_declarations_with_body': c['function_declarations_with_body'],
            'functions_rendered': c['function_declarations'],
            'classes': c['classes'],
            'class_callable_members': c['class_callable_members'],
            'class_properties': c['class_properties'],
            'variable_declarations': c['variable_declarations'],
            'variable_initializers': c['variable_initializers'],
            'arrow_or_function_initializers': c['arrow_or_function_initializers'],
            'callable_inventory': callable_inventory,
            'recursive_function_like_constructs': c['recursive_function_like_constructs'],
            'recursive_implementation_function_like': c['recursive_implementation_function_like'],
            'function_signature_coverage_pct': pct(c['function_declarations'], callable_inventory),
            'recursive_implementation_signature_coverage_pct': pct(c['function_declarations_with_body'], c['recursive_implementation_function_like']),
            'interface_properties': c['interface_properties'],
            'interface_nonproperty_members': c['interface_nonproperty_members'],
            'jsx_roots': c['jsx_roots'],
            'top_level_effect_statements': c['top_level_effect_statements'],
            'export_declarations': c['export_declarations'],
            'export_assignments': c['export_assignments'],
            'module_declarations': c['module_declarations'],
            'test_files_nearby': len(tests),
            'fixture_files_nearby': len(fixtures),
            'example_tests': tests[:5],
            'metrics': dict(c),
        }
        package_rows.append(row)

    type_item_names = re.findall(r'pub\s+(?:struct|enum|type)\s+([A-Za-z0-9_]+)', types_text)
    function_item_names = re.findall(r'\bfn\s+([A-Za-z0-9_]+)', functions_text)
    type_counts = Counter(type_item_names)
    function_counts = Counter(function_item_names)
    duplicate_types = {k: v for k, v in type_counts.items() if v > 1}
    duplicate_functions = {k: v for k, v in function_counts.items() if v > 1}

    non_tsx_heuristic = []
    for file in manifest['files']:
        source = (ORACLE / file).read_text(encoding='utf-8')
        if (file.endswith('.tsx') or '</' in source or '/>' in source) and not file.endswith('.tsx'):
            non_tsx_heuristic.append(file)

    lines_ir = sum(x['lines'] for x in ir['files'])
    lines_physical = sum(physical_lines(ORACLE / x) for x in manifest['files'])
    bytes_extracted = sum(os.path.getsize(ORACLE / x) for x in manifest['files'])
    assigned_lines = sum(row['source_lines'] for row in package_rows)
    assigned_bytes = sum(row['source_bytes'] for row in package_rows)
    unsupported_lines = sum(row['unsupported_lines'] for row in package_rows)
    unsupported_bytes = sum(row['unsupported_bytes'] for row in package_rows)
    ext_counts = Counter(x.rsplit('.', 1)[-1] for x in manifest['files'])

    generated_evidence = {}
    for label, file, needle in [
        ('duplicate_config_struct', TMP / 'types.generated.rs', 'pub struct Config {'),
        ('schema_output_alias', TMP / 'types.generated.rs', 'pub type SchemaOutput ='),
        ('branded_alias', TMP / 'types.generated.rs', 'pub type PluginOperationRunId ='),
        ('context_struct', TMP / 'types.generated.rs', 'pub struct Context {'),
        ('cos_operation_signature', TMP / 'functions.generated.rs', 'pub async fn cos_operation'),
        ('duplicate_apply_function', TMP / 'functions.generated.rs', 'pub fn apply(ctx: Context) -> () {'),
        ('duplicate_main_function', TMP / 'functions.generated.rs', 'pub async fn main() -> () {'),
    ]:
        lines = Path(file).read_text(encoding='utf-8').splitlines()
        matches = [i for i, line in enumerate(lines, 1) if needle in line]
        if matches:
            generated_evidence[label] = {
                'generated_path': str(file),
                'first_line': matches[0],
                'occurrences': len(matches),
                'excerpt': excerpt(file, matches[0], 2),
            }

    try:
        json.loads(jsxmap_text)
        jsxmap_machine_readable = True
        jsxmap_error = None
    except Exception as error:
        jsxmap_machine_readable = False
        jsxmap_error = str(error)

    totals = {
        'packages': len(lane['packages']),
        'target_scopes': len({x['target_scope'] for x in lane['packages']}),
        'unit_ids_declared': len(lane.get('unit_ids', [])),
        'lane_loc_metadata': lane.get('loc'),
        'assigned_file_occurrences': len(assigned),
        'unique_assigned_files': len({x['file'] for x in assigned}),
        'supported_source_files': sum(row['supported_source_files'] for row in package_rows),
        'unsupported_assigned_files': sum(row['unsupported_assigned_files'] for row in package_rows),
        'bundle_manifest_files': len(manifest['files']),
        'ir_files': len(ir['files']),
        'files_with_no_declarations': len(files_with_no_declarations),
        'extracted_file_coverage_all_pct': pct(len(ir_files), len(assigned)),
        'extracted_file_coverage_supported_pct': pct(len(ir_files), sum(row['supported_source_files'] for row in package_rows)),
        'assigned_lines': assigned_lines,
        'assigned_bytes': assigned_bytes,
        'supported_physical_lines': lines_physical,
        'supported_bytes': bytes_extracted,
        'unsupported_lines': unsupported_lines,
        'unsupported_bytes': unsupported_bytes,
        'unsupported_line_pct': pct(unsupported_lines, assigned_lines),
        'ir_reported_lines': lines_ir,
        'ir_line_inflation': lines_ir - lines_physical,
        'imports': sum(row['imports'] for row in package_rows),
        'exports_array_entries': sum(row['exports'] for row in package_rows),
        'interfaces': global_counter['interfaces'],
        'enums': global_counter['enums'],
        'type_aliases': global_counter['type_aliases'],
        'function_declarations': global_counter['function_declarations'],
        'function_declarations_with_body': global_counter['function_declarations_with_body'],
        'classes': global_counter['classes'],
        'class_callable_members': global_counter['class_callable_members'],
        'class_properties': global_counter['class_properties'],
        'variable_declarations': global_counter['variable_declarations'],
        'variable_initializers': global_counter['variable_initializers'],
        'arrow_or_function_initializers': global_counter['arrow_or_function_initializers'],
        'callable_inventory': sum(row['callable_inventory'] for row in package_rows),
        'functions_rendered': len(function_item_names),
        'function_signature_coverage_pct': pct(len(function_item_names), sum(row['callable_inventory'] for row in package_rows)),
        'recursive_function_like_constructs': function_inventory['totalFunctionLikeConstructs'],
        'recursive_implementation_function_like': function_inventory['totalImplementationBearingConstructs'],
        'recursive_implementation_signature_coverage_pct': pct(global_counter['function_declarations_with_body'], function_inventory['totalImplementationBearingConstructs']),
        'unrendered_implementation_function_like': max(0, function_inventory['totalImplementationBearingConstructs'] - global_counter['function_declarations_with_body']),
        'interface_properties': global_counter['interface_properties'],
        'interface_nonproperty_members': global_counter['interface_nonproperty_members'],
        'jsx_roots': skeleton_index['jsxRoots'],
        'jsx_files': len(set(jsx_files)),
        'top_level_effect_statements': global_counter['top_level_effect_statements'],
        'export_declarations': global_counter['export_declarations'],
        'export_assignments': global_counter['export_assignments'],
        'module_declarations': global_counter['module_declarations'],
        'duplicate_type_item_names': len(duplicate_types),
        'duplicate_type_item_extra_definitions': sum(v - 1 for v in duplicate_types.values()),
        'duplicate_function_names': len(duplicate_functions),
        'duplicate_function_extra_definitions': sum(v - 1 for v in duplicate_functions.values()),
        'parse_files_checked': parse['filesChecked'],
        'parse_files_with_diagnostics': parse['filesWithParseDiagnostics'],
        'parse_diagnostic_count': parse['diagnosticCount'],
        'extension_counts': dict(sorted(ext_counts.items())),
        'non_tsx_files_tsx_heuristic': len(non_tsx_heuristic),
        'test_files_nearby_total': sum(row['test_files_nearby'] for row in package_rows),
        'fixture_files_nearby_total': sum(row['fixture_files_nearby'] for row in package_rows),
    }

    quality = {
        'schema': 'dsh-vm3-ts2rust-conversion-quality-v1',
        'lane': LANE,
        'status': 'complete-with-gaps',
        'baseline': {
            'rewrite_checkout': str(REWRITE),
            'rewrite_commit': revision,
            'oracle_checkout': str(ORACLE),
            'pipeline_files': [
                'rust/tools/TS2RUST.md', 'rust/tools/ts2rust-extract.mjs',
                'rust/tools/ts2rust-skeleton.mjs', 'rust/tools/ts2rust_bundle.py',
            ],
        },
        'commands': [
            {'cwd': str(REWRITE), 'command': COMMAND, 'exit_code': 0, 'stdout_stderr': 'wrote ts2rust-ir.json: 441 files; wrote skeletons: 460 interfaces, 4 enums, 204 aliases, 1283 functions, 16 jsx roots; wrote 441 source files'},
            {'cwd': str(REWRITE), 'command': 'git rev-parse HEAD', 'exit_code': 0, 'stdout_stderr': revision},
            {'cwd': str(REWRITE), 'command': f'node {ARTIFACT_DIR / "validate_parse.mjs"} {ORACLE} {TMP / "bundle-manifest.json"} /tmp/ts2rust-parse-diagnostics.json', 'exit_code': 0, 'stdout_stderr': f"filesWithParseDiagnostics={parse['filesWithParseDiagnostics']}; diagnosticCount={parse['diagnosticCount']}"},
            {'cwd': str(REWRITE), 'command': f'node {ARTIFACT_DIR / "validate_function_inventory.mjs"} {ORACLE} {TMP / "bundle-manifest.json"} /tmp/ts2rust-function-inventory.json', 'exit_code': 0, 'stdout_stderr': f"totalFunctionLikeConstructs={function_inventory['totalFunctionLikeConstructs']}; totalImplementationBearingConstructs={function_inventory['totalImplementationBearingConstructs']}"},
            {'cwd': str(REWRITE), 'command': f'python3 {ARTIFACT_DIR / "analyze_pipeline.py"}', 'exit_code': 0, 'stdout_stderr': 'wrote compact validation artifacts'},
        ],
        'totals': totals,
        'declaration_kind_counts': dict(declaration_kinds),
        'interface_member_kind_counts': dict(interface_member_kinds),
        'class_member_kind_counts': dict(class_member_kinds),
        'class_member_modifier_counts': dict(class_modifier_kinds),
        'parameter_gap_counts': dict(param_stats),
        'type_alias_shape_counts': dict(alias_shape),
        'generic_declaration_counts': dict(generic_stats),
        'duplicates': {
            'types': dict(sorted(duplicate_types.items(), key=lambda x: (-x[1], x[0]))),
            'functions': dict(sorted(duplicate_functions.items(), key=lambda x: (-x[1], x[0]))),
        },
        'parse_diagnostics': parse,
        'files_with_no_declarations': files_with_no_declarations,
        'recursive_function_inventory': {
            'totals': function_inventory['totals'],
            'implementationTotals': function_inventory['implementationTotals'],
            'totalFunctionLikeConstructs': function_inventory['totalFunctionLikeConstructs'],
            'totalImplementationBearingConstructs': function_inventory['totalImplementationBearingConstructs'],
            'validation_script': 'validate_function_inventory.mjs',
        },
        'tsx_heuristic_non_tsx_files': non_tsx_heuristic,
        'jsxmap_machine_readable_json': jsxmap_machine_readable,
        'jsxmap_json_error': jsxmap_error,
        'semantic_lexical_scan': semantics,
        'targeted_semantic_counts': targeted_semantic_counts,
        'generated_targeted_evidence': generated_evidence,
        'per_package': package_rows,
        'notes': [
            'No supported .ts/.tsx/.js/.mjs file was missing from the IR; the 22 missing assignments are unsupported .css/.py inputs filtered by ts2rust_bundle.py.',
            'The IR preserves full top-level declaration text, but the skeleton does not render classes, variables, top-level effects, module augmentation, re-exports, or export assignments.',
            'Recursive callable inventory counts implementation-bearing nested functions, arrows, object/class methods, constructors, and accessors; it is larger than the simpler top-level/class/arrow approximation and makes true skeleton coverage lower.',
            'Generated files were inspected only as temporary pipeline output and are not copied wholesale into these artifacts.',
        ],
    }

    def write_json(name, value):
        (ARTIFACT_DIR / name).write_text(json.dumps(value, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')

    write_json('conversion-quality.json', quality)

    csv_columns = [
        'source', 'crate', 'target_scope', 'lane_loc', 'assigned_files', 'supported_source_files',
        'unsupported_assigned_files', 'extracted_files', 'file_coverage_all_pct', 'file_coverage_supported_pct',
        'source_lines', 'source_bytes', 'extracted_source_lines_physical', 'extracted_source_bytes',
        'unsupported_lines', 'unsupported_bytes', 'imports', 'exports', 'interfaces', 'enums', 'type_aliases',
        'function_declarations', 'function_declarations_with_body', 'functions_rendered', 'classes', 'class_callable_members', 'variable_declarations',
        'arrow_or_function_initializers', 'callable_inventory', 'function_signature_coverage_pct',
        'interface_properties', 'interface_nonproperty_members', 'jsx_roots', 'recursive_function_like_constructs', 'recursive_implementation_function_like', 'recursive_implementation_signature_coverage_pct', 'top_level_effect_statements',
        'export_declarations', 'export_assignments', 'module_declarations', 'test_files_nearby', 'fixture_files_nearby',
    ]
    with open(ARTIFACT_DIR / 'crate-unit-coverage.csv', 'w', newline='', encoding='utf-8') as handle:
        writer = csv.DictWriter(handle, fieldnames=csv_columns)
        writer.writeheader()
        for row in package_rows:
            writer.writerow({key: row.get(key) for key in csv_columns})

    unhandled = [
        {
            'severity': 'critical', 'category': 'skeleton/rendering', 'id': 'flat-namespace-collisions',
            'finding': f"Generated Rust skeleton concatenates all sources into two flat files: {totals['duplicate_type_item_extra_definitions']} extra duplicate type-item definitions across {totals['duplicate_type_item_names']} names and {totals['duplicate_function_extra_definitions']} extra duplicate function definitions across {totals['duplicate_function_names']} names.",
            'evidence': {
                'tool_paths': ['rust/tools/ts2rust-skeleton.mjs:109-121'],
                'examples': [generated_evidence.get('duplicate_config_struct'), generated_evidence.get('duplicate_apply_function'), generated_evidence.get('duplicate_main_function')],
                'top_type_duplicates': dict(list(sorted(duplicate_types.items(), key=lambda x: -x[1]))[:8]),
                'top_function_duplicates': dict(list(sorted(duplicate_functions.items(), key=lambda x: -x[1]))[:8]),
            },
            'impact': 'The skeleton is not compilable even before missing bodies are considered; identical unrelated plugin apply/main/Config symbols overwrite or collide semantically.',
            'strengthening': 'Emit one Rust module per source file or crate/target scope, namespace references, and fail generation on duplicate fully qualified items.',
        },
        {
            'severity': 'critical', 'category': 'skeleton/rendering', 'id': 'classes-not-rendered',
            'finding': f"{global_counter['classes']} classes, {global_counter['class_callable_members']} constructors/methods/accessors, and {global_counter['class_properties']} class properties are present in IR but have zero representation in types.generated.rs or functions.generated.rs.",
            'evidence': {
                'tool_paths': ['rust/tools/ts2rust-skeleton.mjs:116-122'],
                'source_examples': [
                    {'path': 'packages/extensions/cordis-host-runner/src/index.ts', 'line': 145, 'construct': 'DynamicCordisRunnerService'},
                    {'path': 'packages/boot/plugin-manager/src/index.ts', 'line': 325, 'construct': 'PluginManager'},
                    {'path': 'vendor/cordis/src/fiber.ts', 'line': 214, 'construct': 'Fiber'},
                ],
                'class_member_kinds': dict(class_member_kinds),
            },
            'impact': 'Most plugin lifecycle, remote service, registry, disposal, and state-machine behavior in this lane is absent from the executable skeleton.',
            'strengthening': 'Render explicit Rust struct/impl blocks with constructor, visibility, static state, inheritance/trait substitution, decorators, and disposal methods marked as conversion tasks.',
        },
        {
            'severity': 'critical', 'category': 'extractor+skeleton', 'id': 'variable-statements-never-rendered',
            'finding': f"{global_counter['variable_declarations']} top-level variable declarations ({global_counter['variable_initializers']} with initializers; {global_counter['arrow_or_function_initializers']} arrow/function initializers) are extracted as kind FirstStatement but the renderer accepts only VariableStatement, so none can render.",
            'evidence': {
                'tool_paths': ['rust/tools/ts2rust-extract.mjs:21,119-120', 'rust/tools/ts2rust-skeleton.mjs:99-106,120-121'],
                'declaration_kind_counts': {'FirstStatement': declaration_kinds['FirstStatement'], 'VariableStatement': declaration_kinds['VariableStatement']},
                'source_examples': [
                    {'path': 'apps/cli/src/profile-boot.ts', 'line': 293, 'text': 'const dispose = (): Promise<void> => disposal ??= ...'},
                    {'path': 'apps/desktop/scripts/installed-update-cos.ts', 'line': 78, 'text': 'async function* bytes() ... is nested inside an object method, while top-level constants are also omitted'},
                ],
            },
            'impact': 'Constants, schema/config objects, closures, arrow functions, and plugin wiring facts vanish from the Rust starting point even though their text is in the IR.',
            'strengthening': 'Use ts.SyntaxKind.VariableStatement numeric equality or ts.isVariableStatement for renderer eligibility; render const/static data and arrow-function signatures explicitly.',
        },
        {
            'severity': 'critical', 'category': 'skeleton/rendering', 'id': 'top-level-effects-omitted',
            'finding': f"{global_counter['top_level_effect_statements']} top-level executable effect statements plus {global_counter['export_assignments']} export assignments are not represented in the function skeleton.",
            'evidence': {
                'declaration_counts': {k: declaration_kinds[k] for k in ['ExpressionStatement', 'IfStatement', 'TryStatement', 'ForOfStatement', 'ForStatement', 'ExportAssignment']},
                'source_examples': [
                    {'path': 'apps/cli/src/profile-boot.ts', 'line': 317, 'text': "process.on('SIGTERM', ...)"},
                    {'path': 'apps/cli/src/profile-boot.ts', 'line': 339, 'text': 'await hostCtx.plugin(PluginPackages, ...)'},
                    {'path': 'apps/desktop/src/main.ts', 'line': 872, 'text': 'ipcMain.on(PLATFORM_IPC.bootstrap, ...)'},
                ],
            },
            'impact': 'Application entry points and plugin registration/disposal effects are exactly the behavior being migrated, yet the skeleton contains no executable locations for them.',
            'strengthening': 'Create per-file init/entry stubs containing every top-level effect in source order, with explicit ownership and async-runtime mapping tasks.',
        },
        {
            'severity': 'critical', 'category': 'semantic conversion', 'id': 'type-algebra-and-generics-erased',
            'finding': f"{alias_shape['complex_aliases']} of {global_counter['type_aliases']} type aliases ({pct(alias_shape['complex_aliases'], global_counter['type_aliases'])}%) are conditional/mapped/utility/intersection/nonliteral-union/function-shaped; generic parameters are absent as structured IR for {generic_stats['functions']} functions, {generic_stats['type_aliases']} aliases, {generic_stats['interfaces']} interfaces, and {generic_stats['classes']} classes.",
            'evidence': {
                'source_examples': [
                    {'path': 'vendor/schemastery/src/index.ts', 'line': 11, 'text': 'export type From<X> = nested conditional type algebra'},
                    {'path': 'vendor/schemastery/src/index.ts', 'line': 36, 'text': 'TupleS/TupleT recursive mapped tuple types'},
                    {'path': 'apps/desktop-publisher/src/cos-operation.ts', 'line': 6, 'text': 'cosOperation<T>(..., operation: () => Promise<T>): Promise<T>'},
                ],
                'generated_examples': [generated_evidence.get('schema_output_alias'), generated_evidence.get('cos_operation_signature')],
                'alias_shape_counts': dict(alias_shape),
            },
            'impact': 'Rust signatures invent nonexistent types or erase type parameters, making mechanical conversion unsound for validation schemas, branded IDs, callbacks, unions, and wire shapes.',
            'strengthening': 'Capture typeParameters, constraint/default metadata, decorators, variance-relevant readonly/nullability, and represent unions as Rust enums rather than flattened identifiers.',
        },
        {
            'severity': 'critical', 'category': 'extractor+skeleton', 'id': 'recursive-callable-inventory-mostly-unrendered',
            'finding': f"Recursive validation finds {function_inventory['totalFunctionLikeConstructs']} function-like constructs ({function_inventory['totalImplementationBearingConstructs']} implementation-bearing) in supported sources. The skeleton emits {len(function_item_names)} top-level function signatures, but only {global_counter['function_declarations_with_body']} of those source declarations have bodies. That covers {pct(global_counter['function_declarations_with_body'], function_inventory['totalImplementationBearingConstructs'])}% of implementation-bearing callables and leaves {function_inventory['totalImplementationBearingConstructs'] - global_counter['function_declarations_with_body']} without rendered implementations.",
            'evidence': {
                'validation_script': 'validate_function_inventory.mjs',
                'totals': function_inventory['totals'],
                'implementationTotals': function_inventory['implementationTotals'],
                'note': 'Counts overlap with the class and variable gaps above; this item is the aggregate callable denominator rather than an additional disjoint defect count.',
            },
            'impact': 'Closures, object-literal methods, nested functions, class methods, constructors, and accessors carry most lane behavior but are absent as explicit conversion units.',
            'strengthening': 'Build a recursive callable inventory with stable source-qualified IDs and require every implementation-bearing callable to have a Rust conversion task, even when its final form becomes a closure or trait method.',
        },
        {
            'severity': 'high', 'category': 'extractor coverage', 'id': 'unsupported-assigned-inputs-filtered',
            'finding': f"22 of 463 assigned files ({pct(22, 463)}%) are absent because the bundle filters to .ts/.tsx/.js/.mjs: 7 CSS files and 15 Python files, totaling {unsupported_lines} lines and {unsupported_bytes} bytes ({pct(unsupported_lines, assigned_lines)}% of assigned lines).",
            'evidence': {
                'tool_paths': ['rust/tools/ts2rust_bundle.py:50-51'],
                'unsupported_files': sorted({x for row in package_rows for x in row['unsupported_files']}),
            },
            'impact': 'The pipeline can report success while dropping the exact CSS/localization assets and Python SDK oracle/implementation inputs assigned to the lane.',
            'strengthening': 'Manifest unsupported inputs as first-class non-TypeScript extraction records with hashes and required manual conversion tasks instead of silently omitting them.',
        },
        {
            'severity': 'high', 'category': 'extractor coverage', 'id': 'interface-module-event-contracts-incomplete',
            'finding': f"{global_counter['interface_nonproperty_members']} non-property interface members, {global_counter['interface_heritage_count'] if 'interface_heritage_count' in global_counter else sum(row['metrics'].get('interface_heritage', 0) for row in package_rows)} inherited interface clauses, and {global_counter['module_declarations']} module/namespace declarations are extracted only partially or not rendered.",
            'evidence': {
                'interface_member_kind_counts': dict(interface_member_kinds),
                'module_examples': [
                    {'path': 'packages/boot/app-boot/src/index.ts', 'line': 44, 'text': "declare module '@deepseek-ai/cordis'"},
                    {'path': 'packages/boot/app-boot/src/index.ts', 'line': 52, 'text': 'interface Events augmented with app-boot/config-reload'},
                    {'path': 'vendor/cordis/src/context.ts', 'line': 16, 'text': 'export interface Context followed by export class Context declaration merging'},
                ],
            },
            'impact': 'Cordis declaration merging, event payload methods, call/index signatures, and service augmentation are central typed contracts that do not survive the skeleton.',
            'strengthening': 'Extract merged declarations as explicit merged-interface graphs and event maps; fail when interface members have no renderer.',
        },
        {
            'severity': 'high', 'category': 'extractor coverage', 'id': 'decorators-not-structured',
            'finding': '39 TypeScript decorator lines (35 @Remote, 4 @Inject) occur in supported sources; decorators are not structured on class/member IR and classes are not rendered.',
            'evidence': {
                'source_examples': [
                    {'path': 'packages/boot/plugin-manager/src/index.ts', 'line': 417, 'text': '@Remote'},
                    {'path': 'packages/extensions/cordis-host-runner/src/index.ts', 'line': 248, 'text': "@Remote('undefineFromPanel')"},
                    {'path': 'packages/boot/hmr/src/index.ts', 'line': 211, 'text': "@Inject('loader')"},
                ],
                'tool_paths': ['rust/tools/ts2rust-extract.mjs:85-93'],
            },
            'impact': 'Remote wire exposure and dependency injection metadata disappear, changing service/API boundaries.',
            'strengthening': 'Capture decorator names, arguments, and source positions on every decorated class/member and render wire-registration tasks.',
        },
        {
            'severity': 'high', 'category': 'semantic conversion', 'id': 'async-streams-and-cancellation',
            'finding': f"Lexical scan found {semantics['async_streams_generators']['lexical_hits']} async-stream/generator/yield hits in {semantics['async_streams_generators']['files']} files and {semantics['class_lifecycle_disposal']['lexical_hits']} disposal/cancellation hits in {semantics['class_lifecycle_disposal']['files']} files; Rust signatures provide no stream/rollback/cancellation mapping.",
            'evidence': {
                'source_examples': semantics['async_streams_generators']['examples'],
                'lifecycle_example': {'path': 'apps/cli/src/profile-boot.ts', 'line': 293, 'text': 'dispose is memoized and aggregates cleanup failures'},
                'stream_example': {'path': 'apps/desktop/scripts/installed-update-cos.ts', 'line': 78, 'text': 'async function* bytes() yields response-body chunks'},
            },
            'impact': 'Backpressure, exactly-once cleanup, abort propagation, and stream finalization are easy to invert or drop in a manual Rust port.',
            'strengthening': 'Classify every async iterable/generator and disposal edge in IR; require explicit tokio stream/oneshot/select/drop-guard conversion notes.',
        },
        {
            'severity': 'high', 'category': 'UI/rendering', 'id': 'jsx-map-not-complete-contract',
            'finding': f"Only {totals['jsx_roots']} JSX roots across {totals['jsx_files']} TSX files are captured. The .jsxmap is concatenated commented JSON objects, not one machine-readable JSON document (parse error: {jsxmap_error}). CSS modules/assets are absent and React state/effect behavior is outside the tree map.",
            'evidence': {
                'jsx_files': sorted(set(jsx_files)),
                'source_examples': [
                    {'path': 'packages/extensions/ui-cordis/src/client/CordisPanel.tsx', 'line': 3, 'text': 'useEffect/useLayoutEffect/useRef/useState imports'},
                    {'path': 'packages/extensions/ui-cordis/src/client/CordisPanel.tsx', 'line': 21, 'text': "import css from './CordisPanel.module.css'"},
                    {'path': 'packages/extensions/ui-cordis/src/client/CordisPanel.tsx', 'line': 140, 'text': 'useLayoutEffect measures DOM geometry'},
                ],
                'missing_css_count': 7,
            },
            'impact': 'A GPUI port based only on the map loses layout measurement, state subscriptions, localization, styles, assets, and event behavior.',
            'strengthening': 'Emit schema-versioned JSON for JSX roots, hook/effect inventory, CSS module references, localized-message keys, and asset dependency edges.',
        },
        {
            'severity': 'medium', 'category': 'extractor coverage', 'id': 'exports-and-reexports-not-graphs',
            'finding': f"{global_counter['export_declarations']} re-export declarations and {global_counter['export_assignments']} export assignments are not converted into a usable module export graph; the exports array contains {totals['exports_array_entries']} entries but omits re-export bindings.",
            'evidence': {'declaration_counts': {'ExportDeclaration': declaration_kinds['ExportDeclaration'], 'ExportAssignment': declaration_kinds['ExportAssignment']}, 'source_example': {'path': 'packages/boot/app-boot/src/index.ts', 'line': 62, 'text': 'export { ... } from ./profile.ts'}},
            'impact': 'Rust module visibility and API surfaces cannot be reconstructed mechanically from the bundle.',
            'strengthening': 'Record export specifiers, source modules, type-only flags, default exports, and export assignments as a directed module graph.',
        },
        {
            'severity': 'medium', 'category': 'extractor robustness', 'id': 'parse-diagnostics-not-captured',
            'finding': f"The extractor records no parse diagnostics even though createSourceFile can produce partial ASTs. Independent validation of this exact run found {parse['filesWithParseDiagnostics']} files with diagnostics out of {parse['filesChecked']}.",
            'evidence': {'tool_paths': ['rust/tools/ts2rust-extract.mjs:96-101'], 'validation_script': 'validate_parse.mjs', 'parse_result': parse},
            'impact': 'Current input parses cleanly under the heuristic, but future extraction regressions would be silent and indistinguishable from valid sparse files.',
            'strengthening': 'Include parseDiagnostics per file and fail the bundle when any diagnostic exists.',
        },
        {
            'severity': 'medium', 'category': 'extractor robustness', 'id': 'tsx-heuristic-and-js-types',
            'finding': f"6 non-.tsx files are parsed as TSX by the '</' or '/>' heuristic; 59 .js/.mjs files are parsed as TypeScript without JSDoc type extraction. In extracted top-level functions, {param_stats['untyped']} parameters have no type and {global_counter['function_missing_return_type']} functions lack a return type.",
            'evidence': {'non_tsx_files': non_tsx_heuristic, 'extension_counts': dict(sorted(ext_counts.items())), 'tool_paths': ['rust/tools/ts2rust-extract.mjs:99-100']},
            'impact': 'Grammar selection can change meaning, and JavaScript lanes lose most signature information into serde_json::Value/f64 placeholders.',
            'strengthening': 'Use file extension/compiler options rather than content sniffing; extract JSDoc types or explicitly mark JS signatures unknown instead of fabricating types.',
        },
        {
            'severity': 'medium', 'category': 'metadata quality', 'id': 'ir-line-count-inflated',
            'finding': f"IR reports {lines_ir} lines versus {lines_physical} physical lines for the same 441 files, an inflation of exactly {lines_ir - lines_physical} lines (one per file).",
            'evidence': {'tool_paths': ['rust/tools/ts2rust-extract.mjs:101'], 'formula': "source.split('\\n').length"},
            'impact': 'Coverage metrics overstate source size systematically and complicate comparisons with lanes.json LOC.',
            'strengthening': 'Use a newline-aware physical line count and record trailing-newline policy explicitly.',
        },
    ]
    write_json('unhandled-constructs.json', {
        'schema': 'dsh-vm3-ts2rust-unhandled-constructs-v1',
        'lane': LANE,
        'severity_order': ['critical', 'high', 'medium'],
        'items': unhandled,
    })

    def file_metrics(rel):
        path = ORACLE / rel
        if not path.exists():
            return {'path': rel, 'exists': False}
        return {'path': rel, 'exists': True, 'lines': physical_lines(path), 'bytes': os.path.getsize(path)}

    fixture_sets = [
        {
            'id': 'plugin-manager-version-parsing', 'priority': 'P0', 'oracle_type': 'pure unit table',
            'source': file_metrics('packages/boot/plugin-manager/tests/versions.spec.ts'),
            'target_crate': 'dsh-boot-plugin-manager', 'target_scope': 'rust/crates/boot/plugin-manager/src/units/u094a',
            'covers': ['registry manifest normalization', 'semantic version ordering', 'malformed pnpm view answers'],
            'reuse_plan': 'Transcribe only the two compact it() cases into JSON input/output rows; do not copy setup because there is none.',
        },
        {
            'id': 'plugin-market-index-body-parse', 'priority': 'P0', 'oracle_type': 'pure parser fixture',
            'source': file_metrics('packages/boot/plugin-market/tests/parse.spec.ts'),
            'target_crate': 'dsh-boot-plugin-market', 'target_scope': 'rust/crates/boot/plugin-market/src/units/u099b',
            'covers': ['UTF-8 validation', 'JSON parse failure', 'format discriminant', 'relative icon URL resolution'],
            'reuse_plan': 'Reuse the inline byte/body rows as compact fixtures; preserve exact error path/reason strings.',
        },
        {
            'id': 'preset-composition-inventory', 'priority': 'P0', 'oracle_type': 'pure structural fixture',
            'source': file_metrics('packages/preset/agent-preset-registry/tests/composition-inventory.spec.ts'),
            'target_crate': 'dsh-preset-agent-preset-registry', 'target_scope': 'rust/crates/preset/agent-preset-registry/src/units/u103b',
            'covers': ['conditional enablement', 'ancestor group inheritance', 'broken composition reporting'],
            'reuse_plan': 'Copy the inline definition tree as a small YAML/JSON fixture and compare row order exactly.',
        },
        {
            'id': 'desktop-locale-cache', 'priority': 'P0', 'oracle_type': 'filesystem persistence fixture',
            'source': file_metrics('apps/desktop/tests/locale-cache.spec.ts'),
            'target_crate': 'dsh-app-desktop', 'target_scope': 'rust/apps/desktop/src/units/u012a',
            'covers': ['locale-cache persistence', 'invalid cache fallback', 'nonblocking read/write failures', 'shipped locale restoration'],
            'reuse_plan': 'Extract cache file bytes and expected message strings for zh-CN/ja plus invalid-cache rows; use temporary directories in Rust tests.',
        },
        {
            'id': 'desktop-host-quit-and-file-drag', 'priority': 'P1', 'oracle_type': 'small host behavior specs',
            'source': [file_metrics('apps/desktop-host/tests/quit-inspection.spec.ts'), file_metrics('apps/desktop-host/tests/file-drag.spec.ts')],
            'target_crate': 'dsh-app-desktop-host', 'target_scope': 'rust/apps/desktop-host/src/units/u019a',
            'covers': ['quit inspection state', 'drag payload validation', 'host process boundary behavior'],
            'reuse_plan': 'Port only narrow arrange/act/assert rows; keep Electron-facing mocks at the boundary.',
        },
        {
            'id': 'cordis-dynamic-lifecycle', 'priority': 'P1', 'oracle_type': 'integration lifecycle spec',
            'source': file_metrics('packages/extensions/tool-cordis/tests/cordis-lifecycle.spec.ts'),
            'target_crate': 'dsh-extensions-tool-cordis', 'target_scope': 'rust/crates/extensions/tool-cordis/src/units/u091',
            'covers': ['dynamic plugin lifecycle', 'host/client orchestration', 'error surfacing'],
            'reuse_plan': 'Extract a small sequence of define/approve/run/stop/remove operations and expected states; do not duplicate the 287-line harness wholesale.',
        },
        {
            'id': 'cordis-ui-status-icons', 'priority': 'P1', 'oracle_type': 'client render behavior spec',
            'source': file_metrics('packages/extensions/ui-cordis/tests/status-icons.client.spec.tsx'),
            'target_crate': 'dsh-extensions-ui-cordis', 'target_scope': 'rust/crates/extensions/ui-cordis/src/units/u098a',
            'covers': ['status-to-icon mapping', 'client render states', 'localized labels'],
            'reuse_plan': 'Convert row/status cases into a compact table; snapshot GPUI semantic output rather than DOM HTML.',
        },
        {
            'id': 'python-sdk-wire-smoke', 'priority': 'P1', 'oracle_type': 'Python black-box contract',
            'source': [file_metrics('python/sdk/tests/test_account_provider_snapshot.py'), file_metrics('python/sdk/tests/test_goal_result_text_runtime.py'), file_metrics('python/sdk/tests/test_working_directory.py')],
            'target_crate': 'dsh-python-sdk', 'target_scope': 'rust/python/sdk/src/units/u018b',
            'covers': ['Python-visible result shapes', 'runtime resolution', 'working-directory behavior'],
            'reuse_plan': 'Because .py inputs are outside the TS extractor, use these compact tests as independent black-box wire oracles; record request/response JSON rather than migrating Python implementation wholesale.',
        },
        {
            'id': 'operation-journal-persistence', 'priority': 'P1', 'oracle_type': 'append/replay persistence spec',
            'source': file_metrics('apps/desktop/tests/operation-journal.spec.ts'),
            'target_crate': 'dsh-app-desktop', 'target_scope': 'rust/apps/desktop/src/units/u012a',
            'covers': ['operation journal persistence', 'crash recovery ordering', 'diagnostic reporting'],
            'reuse_plan': 'Extract representative journal entry byte sequences and replay expectations.',
        },
        {
            'id': 'snapshot-plugin-recommendations-ui', 'priority': 'P1', 'oracle_type': 'recorded-session/UI expected output',
            'source': [
                file_metrics('snapshots/web/plugin-recommendations/snapshot.yml'),
                file_metrics('snapshots/web/plugin-recommendations/offered.expected.md'),
                file_metrics('snapshots/web/plugin-recommendations/dismissed.expected.md'),
                file_metrics('snapshots/web/plugin-recommendations/session.v4.jsonl'),
            ],
            'target_crate': 'dsh-extensions-plugin-recommendations', 'target_scope': 'rust/crates/extensions/plugin-recommendations/src/units/u102a',
            'covers': ['recommended-plugin user-visible copy', 'web composition wiring', 'session-format v4 replay shape'],
            'reuse_plan': 'Reuse the two small expected Markdown files verbatim as compact UI oracles; reference the session JSONL and large schema sidecar by path/hash rather than duplicating them.',
        },
        {
            'id': 'snapshot-cordis-tool-round', 'priority': 'P1', 'oracle_type': 'recorded dynamic-Cordis session oracle',
            'source': [
                file_metrics('snapshots/web/cordis-tool-round/snapshot.yml'),
                file_metrics('snapshots/web/cordis-tool-round/session.v3.jsonl'),
                file_metrics('snapshots/web/cordis-tool-round/session.v2.jsonl'),
            ],
            'target_crate': 'dsh-extensions-tool-cordis', 'target_scope': 'rust/crates/extensions/tool-cordis/src/units/u091',
            'covers': ['dynamic Cordis tool sequence', 'retired-tool historical session compatibility', 'model-visible tool schemas'],
            'reuse_plan': 'Extract the define/run tool-call sequence and a few schema entries into compact JSON; preserve the historical V3/V2 files by reference for migration coverage.',
        },
        {
            'id': 'snapshot-desktop-context', 'priority': 'P2', 'oracle_type': 'recorded desktop-context composition oracle',
            'source': [
                file_metrics('snapshots/sdk/desktop-context/snapshot.yml'),
                file_metrics('snapshots/sdk/desktop-context/cordis.yml'),
                file_metrics('snapshots/sdk/desktop-context/session.v4.jsonl'),
                file_metrics('snapshots/sdk/desktop-context/system-prompt.expected.md'),
            ],
            'target_crate': 'dsh-app-desktop', 'target_scope': 'rust/apps/desktop/src/units/u012a',
            'covers': ['desktop context prompt projection', 'profile composition', 'tool-schema exposure'],
            'reuse_plan': 'Use the small cordis.yml and system-prompt expected output as golden composition evidence; do not duplicate the 41 KiB schema sidecar.',
        },
    ]
    fixture_plan = {
        'schema': 'dsh-vm3-ts2rust-oracle-fixture-plan-v1',
        'lane': LANE,
        'evidence_inventory': {
            'nearby_test_files_total': totals['test_files_nearby_total'],
            'nearby_fixture_files_total': totals['fixture_files_nearby_total'],
            'recorded_session_snapshot_roots': [
                'snapshots/web/plugin-recommendations',
                'snapshots/web/cordis-tool-round',
                'snapshots/sdk/desktop-context',
            ],
            'per_package': [{'source': row['source'], 'test_files_nearby': row['test_files_nearby'], 'fixture_files_nearby': row['fixture_files_nearby'], 'example_tests': row['example_tests']} for row in package_rows],
        },
        'compact_fixture_sets': fixture_sets,
        'missing_or_weak_oracle_evidence': [
            'vendor/cordis, vendor/cosmokit, vendor/loader, vendor/schemastery and other vendored packages have zero checked-in package-level tests in this oracle tree; upstream or downstream integration oracles must be added before relying on conversion.',
            'python/sdk-runtime has zero nearby tests, while all Python implementation files are outside the TS extractor.',
            'apps/web has many end-to-end tests, but most cover the broad web product rather than isolated plugin-apps-shell conversion units; select narrow oracle slices rather than bulk-copying them.',
            'Large desktop packaging tests often depend on platform signing/network credentials; use small golden JSON/plans before attempting process integration parity.',
        ],
        'fixture_rules': [
            'Keep extracted fixtures small and data-only; cite source path/line rather than duplicating large specs.',
            'Prefer exact input/output rows for pure parsers and state machines; use black-box wire/event sequences for plugin lifecycle and process boundaries.',
            'Every Rust conversion unit should name at least one oracle fixture or explicitly record why none exists.',
        ],
    }
    write_json('oracle-fixture-plan.json', fixture_plan)

    # Markdown reports.
    risk_rows = [
        ('Branded/opaque types', 'Precise scans: 83 Branded< hits in 7 files, 10 brandString< hits in 6 files, and 14 unique-symbol hits in 2 files; vendor/cordis/src/context.ts:44-52 uses unique symbol keys. Generated excerpt types.generated.rs:2932 is `pub type PluginOperationRunId = Branded;`.', 'Brand parameters and symbol identity are erased, so distinct IDs become interchangeable or unresolved.', 'plugin-version/plugin-market parser fixtures plus explicit branded-ID negative tests.'),
        ('Serde shape and discriminated unions', f"{alias_shape['complex_aliases']}/{global_counter['type_aliases']} aliases are complex; 40 interface properties union null and 465 are optional. apps/desktop/src/host-process.ts:29 defines a large event union; generated line 1173 flattens it into a 505-character nonexistent type.", 'Serde tagging, missing-vs-null, and discriminants can change wire compatibility.', 'Golden JSON encode/decode round trips for every wire/event/persistence type.'),
        ('Async streams/generators', f'apps/desktop/scripts/installed-update-cos.ts:18 accepts AsyncIterable; lines 78-83 create and finalize an async generator. Scan: {semantics['async_streams_generators']['lexical_hits']} hits in {semantics['async_streams_generators']['files']} files.', 'Rust stream lifetime, cancellation, backpressure and finalizer ordering are not represented by bare async fn signatures.', 'Chunked stream tests with cancellation mid-stream and exact cleanup ordering.'),
        ('Class lifecycle/disposal', f'PluginManager at packages/boot/plugin-manager/src/index.ts:325 has constructor lifecycle effects at lines 394-402; profile disposal at apps/cli/src/profile-boot.ts:293-300 aggregates failures. Scan: {semantics['class_lifecycle_disposal']['lexical_hits']} lexical hits in {semantics['class_lifecycle_disposal']['files']} files.', 'Drop order, exactly-once disposal, abort propagation, and aggregate error semantics can be lost.', 'Dispose/redispose/failure-in-cleanup tests for every service.'),
        ('Plugin registration effects', 'apps/cli/src/profile-boot.ts:339 mounts PluginPackages; PluginManager constructor registers cleanup/fetch effects at lines 394-402. Precise scan: 251 ctx.effect/plugin/inject/scope.effect/register hits in 45 files.', 'Top-level effects and ctx.effect registrations are invisible in the skeleton; plugins may never mount or may leak after HMR.', 'Real-composition boot/HMR disposal tests rather than hand-wired unit tests.'),
        ('Error typing', f'Scan: {semantics['error_typing']['lexical_hits']} lexical hits in {semantics['error_typing']['files']} files, including throw/unknown/catch shapes; apps/cli/src/profile-boot.ts:357-360 combines startup and cleanup errors in AggregateError.', 'Rust anyhow/thiserror conversion can flatten causes, codes, aggregate errors, and remote error taxonomies.', 'Exact error code/message/cause-chain fixtures for each public operation.'),
        ('Event maps', 'packages/boot/app-boot/src/index.ts:52-59 augments Events with app-boot/config-reload; precise scan: 15 ctx.emit(...) hits in 9 files and 27 ctx.on(...) hits in 16 files.', 'Declaration-merged event contracts do not map directly to Rust; payload and ordering guarantees may disappear.', 'Golden event sequences from real composition, including reload/HMR ordering.'),
        ('Persistence formats', f'packages/boot/plugin-manager/src/operations.ts:219-248 reads/writes .plugin-manager/run.json; Scan: {semantics['persistence_formats']['lexical_hits']} lexical hits in {semantics['persistence_formats']['files']} files.', 'JSON shapes, atomic writes, file modes, corrupt-file behavior, and compatibility are not expressed in skeletons.', 'Byte-for-byte golden files plus corrupt/missing/partial write recovery tests.'),
        ('JSX/render behavior', 'packages/extensions/ui-cordis/src/client/CordisPanel.tsx:118-166 uses store hooks, local state, layout measurement, resize listeners, and refresh effects; 16 JSX roots in 7 TSX files are captured.', 'The tree map omits hook semantics, DOM measurements, focus/dismissal, store subscriptions, and event timing.', 'Semantic GPUI render snapshots and interaction tests derived from client specs.'),
        ('Localization/assets', f'CordisPanel.tsx:21 imports a CSS module that is one of 7 unsupported CSS assignments; apps/desktop/tests/locale-cache.spec.ts:15-42 verifies shipped locale restoration. Scan: {semantics['localization_assets']['lexical_hits']} lexical hits in {semantics['localization_assets']['files']} files.', 'Styles, assets, locale keys, fallback order, and cache behavior are outside the IR bundle.', 'Asset inventory plus localized string golden tests for each shipped locale.'),
        ('Process/wire boundaries', f'apps/desktop/src/main.ts:872 registers ipcMain handlers; PluginManager exposes @Remote methods at lines 417+. Scan: {semantics['process_wire_boundaries']['lexical_hits']} lexical hits in {semantics['process_wire_boundaries']['files']} files.', 'Electron IPC, process env/signals, child-process behavior, remote procedure exposure, and web fetch semantics need explicit Rust boundary design.', 'Contract tests at IPC/RPC boundaries with exact request/response and cancellation semantics.'),
    ]
    risk_md = ['# Semantic conversion risk register — plugin-apps-shell', '', 'Lexical hit counts are objective search counts over assigned files, not semantic proof; each row also cites concrete source evidence. The TypeScript oracle checkout is `/Users/devin/repos/deepseek-harness`.', '', '| Risk | Exact evidence | Conversion consequence | Required oracle evidence |', '|---|---|---|---|']
    for row in risk_rows:
        risk_md.append('| ' + ' | '.join(cell.replace('|', '\\|') for cell in row) + ' |')
    risk_md += ['', '## Cross-cutting extraction constraint', '', 'The IR retains top-level declaration text, so these risks are auditable, but the executable skeleton omits classes, variables, top-level effects, decorators, module augmentation, and re-export structure. Treat generated signatures as an index, not as a safe API conversion.']
    (ARTIFACT_DIR / 'semantic-conversion-risks.md').write_text('\n'.join(risk_md) + '\n', encoding='utf-8')

    critical_count = sum(1 for x in unhandled if x['severity'] == 'critical')
    high_count = sum(1 for x in unhandled if x['severity'] == 'high')
    readme = f"""# TS2RUST conversion-quality report — plugin-apps-shell

## Verdict

**Status: complete-with-gaps.** The deterministic pipeline ran successfully at rewrite baseline `{revision}` and extracted every supported TypeScript/JavaScript input, but it is **not yet a safe conversion pipeline for this lane**. It is currently a useful inventory/IR generator with major skeleton-rendering and semantic-contract gaps.

## Exact command and coverage

Run from `/Users/devin/repos/deepseek-harness-gpui`:

```sh
{COMMAND}
```

Observed output: `441` IR files; `460` interfaces, `4` enums, `204` aliases, `1283` functions, `16` JSX roots; bundle manifest `441` files.

- Lane assignment: **38 packages**, **463 unique assigned files**, **85,683 assigned physical lines**, **4,476,902 bytes**.
- Supported TS/JS inputs: **441 files**, all **441/441 (100.0%)** present in IR.
- Unsupported assigned inputs omitted by the bundle filter: **22/463 files (4.75%)** — **7 CSS** and **15 Python** files, **3,606 lines (4.21%)** and **126,692 bytes**.
- No supported-file extraction failure occurred. Independent parse validation using the extractor's exact script-kind heuristic found **0 parse diagnostics in 441 files**. One file (`apps/web/src/vite-env.d.ts`) is validly declaration-free in the IR.
- IR line metadata reports **82,518** lines versus **82,077** physical supported-source lines: exactly **+441** (one per file) due to `source.split('\\n').length` at `rust/tools/ts2rust-extract.mjs:101`.

## Machine-extracted inventory

| Metric | Count / coverage |
|---|---:|
| Imports / export-array entries | {totals['imports']} / {totals['exports_array_entries']} |
| Interfaces / enums / type aliases | {global_counter['interfaces']} / {global_counter['enums']} / {global_counter['type_aliases']} |
| Interface properties / non-property members | {global_counter['interface_properties']} / {global_counter['interface_nonproperty_members']} |
| Top-level function declarations rendered | {global_counter['function_declarations']} / {len(function_item_names)} |
| Callable inventory (top-level functions + arrow initializers + class callable members) | {sum(row['callable_inventory'] for row in package_rows)} |
| Function-signature coverage against that inventory | {pct(len(function_item_names), sum(row['callable_inventory'] for row in package_rows))}% |
| Recursive implementation-bearing function-like constructs / implementation-signature coverage | {function_inventory['totalImplementationBearingConstructs']} / {pct(global_counter['function_declarations_with_body'], function_inventory['totalImplementationBearingConstructs'])}% |
| Classes / class callable members / class properties | {global_counter['classes']} / {global_counter['class_callable_members']} / {global_counter['class_properties']} |
| Variable declarations / initializers / arrow-function initializers | {global_counter['variable_declarations']} / {global_counter['variable_initializers']} / {global_counter['arrow_or_function_initializers']} |
| Top-level effect statements / export assignments / module declarations | {global_counter['top_level_effect_statements']} / {global_counter['export_assignments']} / {global_counter['module_declarations']} |
| JSX roots / TSX files with JSX | {totals['jsx_roots']} / {totals['jsx_files']} |

## Critical objective gaps

1. **Flat generated namespaces collide.** `types.generated.rs` has {totals['duplicate_type_item_extra_definitions']} extra duplicate type-item definitions across {totals['duplicate_type_item_names']} names (`Config` appears 9 times); `functions.generated.rs` has {totals['duplicate_function_extra_definitions']} extra duplicate function definitions across {totals['duplicate_function_names']} names (`apply` 18, `main` 16). Example generated evidence is embedded in `unhandled-constructs.json`.
2. **Most implementation-bearing callables are not conversion units.** Recursive validation finds {function_inventory['totalImplementationBearingConstructs']} implementation-bearing function-like constructs, while the skeleton renders only {global_counter['function_declarations_with_body']} implementation-bearing top-level signatures (**{pct(global_counter['function_declarations_with_body'], function_inventory['totalImplementationBearingConstructs'])}%**), leaving {function_inventory['totalImplementationBearingConstructs'] - global_counter['function_declarations_with_body']} closures/methods/constructors/nested functions outside the conversion checklist.
3. **Classes are absent.** {global_counter['classes']} classes and {global_counter['class_callable_members']} constructors/methods/accessors, including `PluginManager` (`packages/boot/plugin-manager/src/index.ts:325`) and `DynamicCordisRunnerService` (`packages/extensions/cordis-host-runner/src/index.ts:145`), have no skeleton representation.
4. **Variables can never render.** {global_counter['variable_declarations']} variable declarations are labeled `FirstStatement`; the renderer checks `VariableStatement` (`rust/tools/ts2rust-skeleton.mjs:100-106`), so all constants and {global_counter['arrow_or_function_initializers']} top-level arrow/function initializers are omitted.
5. **Top-level execution is absent.** {global_counter['top_level_effect_statements']} effect statements plus {global_counter['export_assignments']} export assignments are not given executable conversion stubs; these include signal registration, Electron IPC registration, and plugin mounting.
6. **TypeScript type algebra is erased.** {alias_shape['complex_aliases']}/{global_counter['type_aliases']} type aliases ({pct(alias_shape['complex_aliases'], global_counter['type_aliases'])}%) are complex. Generated examples fabricate names such as `MExtendsVolatileVolatile` for `SchemaOutput` and erase `T`/`Promise` callback structure in `cosOperation`.

A separate **high-severity lane-coverage gap** is that assigned Python/CSS inputs are silently outside the bundle. This is not an extraction crash, but those inputs are explicitly assigned.

There are **{critical_count} critical** and **{high_count} high** severity items in `unhandled-constructs.json`.

## Semantic conversion risks

The highest-risk semantic areas are branded/opaque IDs, serde/discriminated wire shapes, async streams and cancellation, class disposal, Cordis plugin registration effects, error typing, declaration-merged event maps, durable file formats, React-to-GPUI render behavior, localization/assets, and process/wire boundaries. See `semantic-conversion-risks.md` for exact source-path evidence and required oracle evidence.

## Oracle evidence

The lane has **{totals['test_files_nearby_total']} nearby test files** and **{totals['fixture_files_nearby_total']} fixture files** under package-level `tests/` trees, but coverage is uneven. Strong compact starting points include:

- `packages/boot/plugin-manager/tests/versions.spec.ts` (20 lines)
- `packages/boot/plugin-market/tests/parse.spec.ts` (20 lines)
- `packages/preset/agent-preset-registry/tests/composition-inventory.spec.ts` (27 lines)
- `apps/desktop/tests/locale-cache.spec.ts` (62 lines)
- `apps/desktop-host/tests/quit-inspection.spec.ts` (104 lines) and `file-drag.spec.ts` (87 lines)

Vendored Cordis foundation packages have **zero nearby package-level tests** in this oracle tree, so their conversion requires additional upstream or downstream integration oracles. Recorded-session oracle roots also relevant to this lane include `snapshots/web/plugin-recommendations`, `snapshots/web/cordis-tool-round`, and `snapshots/sdk/desktop-context`. See `oracle-fixture-plan.json` for compact extraction plans.

## Artifact guide

- `conversion-quality.json` — aggregate and per-package machine-readable metrics.
- `crate-unit-coverage.csv` — one row per package/crate/target scope.
- `unhandled-constructs.json` — severity-ranked extractor/skeleton gaps with targeted generated excerpts.
- `semantic-conversion-risks.md` — risk register tied to exact source paths/lines.
- `oracle-fixture-plan.json` — reusable compact oracle fixture plan.
- `analyze_pipeline.py`, `validate_parse.mjs`, and `validate_function_inventory.mjs` — validation scripts used to compute these artifacts.

Temporary generated output under `/tmp/ts2rust-validation-plugin-apps-shell` is intentionally not copied into final artifacts and should be deleted after validation.
"""
    (ARTIFACT_DIR / 'README.md').write_text(readme, encoding='utf-8')

    artifacts = [
        'README.md', 'conversion-quality.json', 'crate-unit-coverage.csv', 'unhandled-constructs.json',
        'semantic-conversion-risks.md', 'oracle-fixture-plan.json', 'structured-output.json',
        'analyze_pipeline.py', 'validate_parse.mjs', 'validate_function_inventory.mjs',
    ]
    critical_findings = (
        f"Pipeline ran and extracted 441/441 supported files, but conversion quality is incomplete: "
        f"22 assigned CSS/Python files are outside extraction; 113 classes/720 callable members, 698 variables, "
        f"top-level effects, decorators, module augmentation, and export graphs are not rendered; recursive validation finds 4,876 implementation-bearing function-like constructs versus only 1,276 implementation-bearing rendered top-level signatures; flat generated Rust has "
        f"{totals['duplicate_type_item_extra_definitions']} duplicate type-item extras and {totals['duplicate_function_extra_definitions']} duplicate function extras; "
        f"144/204 type aliases are complex and type algebra/generics are erased. Oracle tests exist but are uneven, with no nearby tests for vendored foundation packages."
    )
    structured = {
        'lane': LANE,
        'status': 'complete-with-gaps',
        'summary': (
            'Objective validation completed at rewrite baseline ' + revision + '. The deterministic bundle is useful as an inventory/IR oracle, '
            'but not yet sufficient as a conversion pipeline: file-level supported extraction is complete while major executable/type/UI/Python/CSS semantics are missing or unsafe.'
        ),
        'artifacts': [str(ARTIFACT_DIR / x) for x in artifacts],
        'critical_findings': critical_findings,
    }
    write_json('structured-output.json', structured)
    print(json.dumps({'status': 'ok', 'artifact_dir': str(ARTIFACT_DIR), 'totals': totals}, indent=2))


if __name__ == '__main__':
    main()
