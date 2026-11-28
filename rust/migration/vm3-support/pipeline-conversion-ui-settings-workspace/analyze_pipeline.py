#!/usr/bin/env python3
"""Objective TS2RUST conversion-quality analyzer for lane ui-settings-workspace.

Reads only the oracle checkout, rewrite checkout pipeline/assignment metadata, and the
temporary generated bundle. Writes compact machine-readable and Markdown artifacts in
this script's directory. It intentionally does not copy generated IR or skeletons.
"""
import csv
import json
import os
import re
import subprocess
from collections import Counter, defaultdict
from pathlib import Path

ART = Path(__file__).resolve().parent
REWRITE = Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
TMP = Path('/tmp/ts2rust-validation-ui-settings-workspace')
LANE = 'ui-settings-workspace'
COMMAND = "python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane ui-settings-workspace --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-ui-settings-workspace"

def load_json(path):
    with open(path, encoding='utf-8') as f:
        return json.load(f)

def rel_evidence(rel, line, text, limit=140):
    text = ' '.join(str(text).strip().split())
    return {'path': rel, 'line': line, 'snippet': text[:limit]}

def scan_patterns(files, patterns):
    """Return per-pattern count/files/evidence for regexes. Evidence capped but counts exact."""
    out = {}
    for name, pat in patterns.items():
        rx = re.compile(pat)
        hits = []
        count = 0
        hit_files = set()
        for rel in files:
            p = ORACLE / rel
            if not p.exists() or p.suffix == '.css':
                continue
            try:
                lines = p.read_text(encoding='utf-8').splitlines()
            except UnicodeDecodeError:
                continue
            for i, line in enumerate(lines, 1):
                if rx.search(line):
                    count += 1
                    hit_files.add(rel)
                    if len(hits) < 8:
                        hits.append(rel_evidence(rel, i, line))
        out[name] = {'matching_lines': count, 'matching_files': len(hit_files), 'evidence': hits}
    return out

def walk_jsx(node, expressions_with_nested_jsx, expression_nodes, spread_props, element_nodes):
    if not isinstance(node, dict):
        return
    if node.get('type') == 'expression':
        expression_nodes[0] += 1
        text = node.get('text') or ''
        if re.search(r'<[A-Za-z][\w.:-]*[\s>/]', text):
            expressions_with_nested_jsx[0] += 1
    if node.get('type') == 'element':
        element_nodes[0] += 1
        for key, value in (node.get('props') or {}).items():
            if key.startswith('...') or value == 'spread':
                spread_props[0] += 1
    for child in node.get('children') or []:
        walk_jsx(child, expressions_with_nested_jsx, expression_nodes, spread_props, element_nodes)

def main():
    lanes = load_json(REWRITE / 'rust/migration/lanes.json')['lanes']
    lane = next(x for x in lanes if x.get('lane') == LANE)
    packages = lane['packages']
    manifest = load_json(TMP / 'bundle-manifest.json')
    ir = load_json(TMP / 'ts2rust-ir.json')
    skel = load_json(TMP / 'skeleton-index.json')
    types_rs = (TMP / 'types.generated.rs').read_text(encoding='utf-8')
    functions_rs = (TMP / 'functions.generated.rs').read_text(encoding='utf-8')
    empty_struct_count = sum(1 for body in re.findall(r'pub struct\s+\w+\s*\{\n(.*?)\n\}', types_rs, re.S) if not body.strip())
    components_map = (TMP / 'components.generated.jsxmap').read_text(encoding='utf-8')
    head = subprocess.check_output(['git', '-C', str(REWRITE), 'rev-parse', 'HEAD'], text=True).strip()

    ir_by_path = {f['path']: f for f in ir['files']}
    manifest_set = set(manifest['files'])
    ir_set = set(ir_by_path)

    # Parse generated outputs by source comment. Counts are exact even though the
    # skeleton index itself only stores flat names.
    type_source_counts = Counter(re.findall(r'^// source: (.+)$', types_rs, re.M))
    function_source_counts = Counter(re.findall(r'^// source: (.+)$', functions_rs, re.M))
    component_source_counts = Counter(re.findall(r'^// source: (.+)$', components_map, re.M))
    emitted_fn_names = re.findall(r'^pub (?:async )?fn (\w+)\(', functions_rs, re.M)
    emitted_type_names = re.findall(r'^pub (?:struct|enum|type) (\w+)', types_rs, re.M)
    fn_name_counts = Counter(emitted_fn_names)
    type_name_counts = Counter(emitted_type_names)

    rows = []
    aggregate = Counter()
    per_pkg_details = {}
    all_assigned = []
    all_supported = []
    all_excluded = []
    for pkg in packages:
        assigned = list(pkg['files'])
        supported = [x for x in assigned if x.endswith(('.ts', '.tsx', '.js', '.mjs'))]
        excluded = [x for x in assigned if x not in supported]
        all_assigned.extend(assigned)
        all_supported.extend(supported)
        all_excluded.extend(excluded)
        files = [ir_by_path[x] for x in supported if x in ir_by_path]
        missing = [x for x in supported if x not in ir_by_path]
        unexpected = []  # package ownership is unambiguous because paths carry package prefix
        c = Counter()
        decl_kind = Counter()
        variable_initializers = 0
        variable_callable_initializers = 0
        class_method_members = 0
        interface_nonproperty_members = 0
        interface_property_members = 0
        jsx_expression_nodes = [0]
        jsx_nested_expression_nodes = [0]
        jsx_spread_props = [0]
        jsx_element_nodes = [0]
        exported_declarations = 0
        export_entries = 0
        for f in files:
            c['lines'] += f['lines']
            c['bytes'] += f['bytes']
            c['imports'] += len(f['imports'])
            c['type_only_imports'] += sum(1 for x in f['imports'] if x.get('typeOnly'))
            export_entries += len(f['exports'])
            c['jsx_roots'] += len(f.get('jsxRoots') or [])
            for root in f.get('jsxRoots') or []:
                walk_jsx(root, jsx_nested_expression_nodes, jsx_expression_nodes, jsx_spread_props, jsx_element_nodes)
            for d in f['declarations']:
                kind = 'VariableStatement' if d['kind'] == 'FirstStatement' else d['kind']
                decl_kind[kind] += 1
                if d.get('exported'):
                    exported_declarations += 1
                if kind == 'VariableStatement':
                    for v in d.get('variables') or []:
                        init = v.get('initializer')
                        if init is not None:
                            variable_initializers += 1
                            if '=>' in init or re.search(r'\bfunction\b', init):
                                variable_callable_initializers += 1
                elif kind == 'ClassDeclaration':
                    class_method_members += sum(1 for m in d.get('members') or [] if m.get('kind') in {'MethodDeclaration','Constructor','GetAccessor','SetAccessor'})
                elif kind == 'InterfaceDeclaration':
                    for m in d.get('members') or []:
                        if m.get('kind') == 'PropertySignature':
                            interface_property_members += 1
                        else:
                            interface_nonproperty_members += 1
        row = {
            'package': pkg['source'],
            'crate': pkg['crate'],
            'target': pkg['target'],
            'target_scope': pkg['target_scope'],
            'assigned_files': len(assigned),
            'pipeline_input_files': len(supported),
            'asset_or_non_ts_files_excluded': len(excluded),
            'extracted_files': len(files),
            'missing_extracted_files': len(missing),
            'unexpected_extracted_files': len(unexpected),
            'extraction_failures': 0 if not missing else len(missing),
            'source_lines': c['lines'],
            'source_bytes': c['bytes'],
            'imports': c['imports'],
            'type_only_imports': c['type_only_imports'],
            'export_entries': export_entries,
            'exported_declarations': exported_declarations,
            'interfaces': decl_kind['InterfaceDeclaration'],
            'enums': decl_kind['EnumDeclaration'],
            'type_aliases': decl_kind['TypeAliasDeclaration'],
            'function_declarations': decl_kind['FunctionDeclaration'],
            'classes': decl_kind['ClassDeclaration'],
            'class_method_members': class_method_members,
            'interface_property_members': interface_property_members,
            'interface_nonproperty_members': interface_nonproperty_members,
            'variable_statements': decl_kind['VariableStatement'],
            'variable_initializers': variable_initializers,
            'variable_callable_initializers': variable_callable_initializers,
            'export_declarations': decl_kind['ExportDeclaration'],
            'export_assignments': decl_kind['ExportAssignment'],
            'module_declarations': decl_kind['ModuleDeclaration'],
            'functions_rendered': sum(function_source_counts[x] for x in supported),
            'type_blocks_rendered': sum(type_source_counts[x] for x in supported),
            'component_blocks_rendered': sum(component_source_counts[x] for x in supported),
            'jsx_roots': c['jsx_roots'],
            'jsx_element_nodes': jsx_element_nodes[0],
            'jsx_expression_nodes': jsx_expression_nodes[0],
            'jsx_expressions_with_embedded_jsx_text': jsx_nested_expression_nodes[0],
            'jsx_spread_props': jsx_spread_props[0],
            'excluded_files': excluded,
            'missing_files': missing,
        }
        row['function_skeleton_coverage_pct_of_function_declarations'] = round(100.0 * row['functions_rendered'] / row['function_declarations'], 2) if row['function_declarations'] else None
        row['assigned_file_extraction_pct'] = round(100.0 * row['extracted_files'] / row['assigned_files'], 2)
        row['pipeline_input_extraction_pct'] = round(100.0 * row['extracted_files'] / row['pipeline_input_files'], 2) if row['pipeline_input_files'] else 100.0
        rows.append(row)
        per_pkg_details[pkg['source']] = row
        for k, v in row.items():
            if isinstance(v, int):
                aggregate[k] += v

    # Exact global declaration/type/skeleton characteristics.
    all_decl_kind = Counter()
    alias_categories = Counter()
    alias_examples = {}
    generic_function_declarations = []
    generic_type_declarations = []
    for f in ir['files']:
        for d in f['declarations']:
            kind = 'VariableStatement' if d['kind'] == 'FirstStatement' else d['kind']
            all_decl_kind[kind] += 1
            text = d.get('text') or ''
            name = d.get('name') or ''
            if kind == 'FunctionDeclaration' and re.search(r'\b' + re.escape(name) + r'\s*<', text):
                generic_function_declarations.append({'path': f['path'], 'name': name})
            if kind in {'InterfaceDeclaration','TypeAliasDeclaration','ClassDeclaration'} and re.search(r'\b' + re.escape(name) + r'\s*<', text):
                generic_type_declarations.append({'path': f['path'], 'name': name, 'kind': kind})
            if kind == 'TypeAliasDeclaration':
                t = d.get('aliasType') or ''
                if re.search(r'\bBranded<|\bBrand<', t):
                    cat = 'branded/opaque alias'
                elif re.search(r'^keyof\b', t):
                    cat = 'keyof/typeof type query'
                elif re.search(r'\[[\'"\w]+(?:\]\[|\])', t) or '[number]' in t:
                    cat = 'indexed access'
                elif '=>' in t:
                    cat = 'function type'
                elif '|' in t and '&' in t:
                    cat = 'mixed union/intersection'
                elif '|' in t:
                    cat = 'union'
                elif '&' in t:
                    cat = 'intersection'
                elif t.lstrip().startswith('{'):
                    cat = 'object literal'
                elif re.search(r'<.*>', t):
                    cat = 'generic reference'
                else:
                    cat = 'simple/reference'
                alias_categories[cat] += 1
                alias_examples.setdefault(cat, {'path': f['path'], 'name': name, 'aliasType': ' '.join(t.split())[:180]})

    # JSX global shape.
    jsx_counts = Counter()
    jsx_nested_examples = []
    for f in ir['files']:
        expr_nested = [0]; exprs = [0]; spreads = [0]; elems = [0]
        for root in f.get('jsxRoots') or []:
            walk_jsx(root, expr_nested, exprs, spreads, elems)
        jsx_counts['expression_nodes'] += exprs[0]
        jsx_counts['expressions_with_embedded_jsx_text'] += expr_nested[0]
        jsx_counts['spread_props'] += spreads[0]
        jsx_counts['element_nodes'] += elems[0]
        if expr_nested[0] and len(jsx_nested_examples) < 8:
            jsx_nested_examples.append({'path': f['path'], 'count': expr_nested[0]})

    patterns = {
        'branded_or_opaque_types': r'\bBranded<|\bBrand<',
        'streams_workers_network': r'ReadableStream|AsyncIterable|AsyncGenerator|\bfunction\*|\byield\s|\bWorker\b|XMLHttpRequest|\bfetch\(|EventSource|WebSocket',
        'plugin_registration_effects': r'ctx\.(?:effect|on|inject)\b|\.register\(',
        'localization_or_assets': r'\bt\(|locales?|Translations|Translate|\.module\.css',
        'browser_persistence': r'localStorage|sessionStorage|indexedDB',
        'typed_errors_and_catch': r'HarnessError|instanceof Error|catch\s*\(|catch\s*\w*:\s*unknown',
        'event_maps_and_discriminators': r'EventMap|type:\s*[\'"][A-Za-z0-9_-]+/[A-Za-z0-9_-]+[\'"]',
        'wire_serialization_validation': r'RemoteResult|JSON\.parse|JSON\.stringify|parseValue|z\.object|schema',
        'lifecycle_disposal_timers_listeners': r'\bdispose\b|\bunmount\b|AbortController|addEventListener|removeEventListener|setInterval|setTimeout|clearInterval|clearTimeout',
        'class_declarations': r'^(?:export\s+)?(?:abstract\s+)?class\s',
    }
    scans = scan_patterns(all_supported, patterns)

    # Tests and oracle evidence. Count files below each assigned package tests dir; size-ranked compact examples.
    test_rows = []
    total_test_files = 0
    total_spec_files = 0
    total_expected_files = 0
    total_test_bytes = 0
    for pkg in packages:
        testdir = ORACLE / pkg['source'] / 'tests'
        entries = []
        if testdir.is_dir():
            for dp, dns, fns in os.walk(testdir):
                dns[:] = [x for x in dns if x not in {'node_modules','lib','dist'}]
                for fn in fns:
                    p = Path(dp) / fn
                    try: size = p.stat().st_size
                    except OSError: size = 0
                    rel = str(p.relative_to(ORACLE))
                    entries.append({'path': rel, 'bytes': size})
        entries.sort(key=lambda x: (x['bytes'], x['path']))
        specs = [x for x in entries if re.search(r'\.(?:spec|test)\.tsx?$', x['path'])]
        expected = [x for x in entries if '/expected/' in x['path'] or x['path'].endswith(('.txt','.json','.snap'))]
        helpers = [x for x in entries if x not in specs and x not in expected]
        total_test_files += len(entries); total_spec_files += len(specs); total_expected_files += len(expected); total_test_bytes += sum(x['bytes'] for x in entries)
        test_rows.append({
            'package': pkg['source'], 'crate': pkg['crate'], 'test_files': len(entries), 'spec_files': len(specs),
            'expected_fixture_files': len(expected), 'helper_files': len(helpers), 'test_bytes': sum(x['bytes'] for x in entries),
            'smallest_reusable_fixtures': entries[:5],
        })

    # Recorded-session web snapshots provide end-to-end UI/process oracles for several lane packages.
    snapshot_relevance = {
        'file-upload-round': ['packages/client/file-upload'],
        'changed-files-turn': ['packages/client/ui-deliverables'],
        'present': ['packages/client/ui-deliverables'],
        'present-after-closing-reply': ['packages/client/ui-deliverables'],
        'document-preview': ['packages/client/ui-sidebar-documentpreview'],
        'excel-opc': ['packages/client/ui-sidebar-documentpreview'],
        'sidebar-browser': ['packages/client/ui-sidebar-browser'],
        'schedule-catalog': ['packages/client/ui-schedule'],
        'subagent-fork-schedule': ['packages/client/ui-schedule', 'packages/client/ui-subagent'],
        'workspace-management': ['packages/client/ui-workspace'],
        'workspace-recency': ['packages/client/ui-workspace'],
        'default-workspace': ['packages/client/ui-workspace'],
        'navigation-panes': ['packages/client/ui-workspace', 'packages/client/ui-sidebar'],
        'plugin-recommendations': ['packages/client/ui-plugin-recommendations'],
        'creation-recommendations': ['packages/client/ui-plugin-recommendations', 'packages/client/ui-agent-preset'],
        'minimal-preset': ['packages/client/ui-agent-preset'],
        'preset-migration': ['packages/client/ui-agent-preset'],
        'open-in-app-ssh': ['packages/client/ui-open-in-app'],
        'workflow-run': ['packages/client/ui-workflow-run'],
        'subagent-conversation': ['packages/client/ui-subagent'],
        'skill-tool-row': ['packages/client/ui-skill'],
        'background-job-list': ['packages/client/ui-jobs'],
        'pwsh-terminal': ['packages/client/ui-sidebar-terminal'],
    }
    snapshot_rows = []
    snaproot = ORACLE / 'snapshots' / 'web'
    for name, relevant_packages in sorted(snapshot_relevance.items()):
        scenario = snaproot / name
        if not scenario.is_dir():
            continue
        files = []
        for fn in sorted(os.listdir(scenario)):
            p = scenario / fn
            if p.is_file():
                files.append({'path': str(p.relative_to(ORACLE)), 'bytes': p.stat().st_size})
        expected = [x['path'] for x in files if x['path'].endswith('.expected.md')]
        sessions = [x['path'] for x in files if re.search(r'session(?:\.\d+)?(?:\.v\d+)?\.jsonl$', x['path'])]
        snapshot_rows.append({
            'scenario': name,
            'relevant_packages': relevant_packages,
            'files': len(files),
            'bytes': sum(x['bytes'] for x in files),
            'session_inputs': sessions,
            'expected_outputs': expected,
            'snapshot_config': f'snapshots/web/{name}/snapshot.yml' if (scenario / 'snapshot.yml').exists() else None,
        })

    # Generated-output flat-name collisions.
    duplicate_functions = {k:v for k,v in fn_name_counts.items() if v > 1}
    duplicate_types = {k:v for k,v in type_name_counts.items() if v > 1}
    duplicate_function_extra = sum(v-1 for v in duplicate_functions.values())
    duplicate_type_extra = sum(v-1 for v in duplicate_types.values())

    extraction_coverage = {
        'assigned_files': len(all_assigned),
        'pipeline_input_files_after_extension_filter': len(all_supported),
        'excluded_asset_or_non_ts_files': len(all_excluded),
        'excluded_pct_of_assigned': round(100*len(all_excluded)/len(all_assigned),2),
        'manifest_files': len(manifest['files']),
        'ir_files': len(ir['files']),
        'skeleton_sources': len(skel['sources']),
        'missing_supported_files': sorted(set(all_supported)-ir_set),
        'unexpected_ir_files': sorted(ir_set-set(all_supported)),
        'manifest_equals_extension_filtered_assignments': manifest['files'] == sorted(dict.fromkeys(all_supported)),
        'ir_file_set_equals_manifest': ir_set == manifest_set,
    }

    global_metrics = {
        'baseline': {'rewrite_head': head, 'required_baseline': '4e26708c6b', 'oracle_root': str(ORACLE), 'rewrite_root': str(REWRITE), 'rewrite_node_modules_typescript_present': (REWRITE / 'node_modules' / 'typescript').exists(), 'typescript_resolution': 'extractor createRequire(path.join(root, package.json)) resolves oracle typescript; no rewrite-checkout symlink was recreated'},
        'command': COMMAND,
        'exit_status': 0,
        'lane': {'name': LANE, 'mode': lane.get('mode'), 'domains': lane.get('domains'), 'packages': len(packages), 'declared_loc': sum(p.get('loc',0) for p in packages)},
        'file_coverage': extraction_coverage,
        'source_totals': {k: aggregate[k] for k in ['source_lines','source_bytes','imports','type_only_imports','export_entries','exported_declarations']},
        'declarations_extracted': dict(sorted(all_decl_kind.items())),
        'aggregate_members_and_variables': {k: aggregate[k] for k in ['interface_property_members','interface_nonproperty_members','class_method_members','variable_statements','variable_initializers','variable_callable_initializers','export_declarations','export_assignments','module_declarations']},
        'skeleton_index_counts': {'interfaces': len(skel['interfaces']), 'enums': len(skel['enums']), 'typeAliases': len(skel['typeAliases']), 'functions': len(skel['functions']), 'jsxRoots': skel['jsxRoots']},
        'generated_output_counts': {
            'pub_type_aliases': len(re.findall(r'^pub type ', types_rs, re.M)),
            'pub_structs': len(re.findall(r'^pub struct ', types_rs, re.M)),
            'pub_enums': len(re.findall(r'^pub enum ', types_rs, re.M)),
            'empty_structs': sum(1 for body in re.findall(r'pub struct\s+\w+\s*\{\n(.*?)\n\}', types_rs, re.S) if not body.strip()),
            'pub_functions': len(re.findall(r'^pub (?:async )?fn ', functions_rs, re.M)),
            'pub_async_functions': len(re.findall(r'^pub async fn ', functions_rs, re.M)),
            'todo_bodies': functions_rs.count('todo!("port exact TypeScript body from migration IR")'),
            'serde_value_parameters': functions_rs.count(': serde_json::Value'),
            'serde_value_returns': len(re.findall(r'-> serde_json::Value', functions_rs)),
        },
        'flat_output_collisions': {
            'duplicate_function_names': duplicate_functions,
            'duplicate_function_name_count': len(duplicate_functions),
            'duplicate_function_extra_definitions': duplicate_function_extra,
            'duplicate_type_names': duplicate_types,
            'duplicate_type_name_count': len(duplicate_types),
            'duplicate_type_extra_definitions': duplicate_type_extra,
        },
        'type_alias_shape_categories': {'counts': dict(sorted(alias_categories.items())), 'examples': alias_examples},
        'generics': {
            'generic_function_declarations': len(generic_function_declarations),
            'generic_type_declarations': len(generic_type_declarations),
            'examples': (generic_function_declarations + generic_type_declarations)[:12],
        },
        'jsx_shape': dict(jsx_counts) | {'embedded_jsx_expression_examples': jsx_nested_examples},
        'generated_snippet_examples': [
            {'generated_file':'types.generated.rs','generated_lines':'5-6','source':'packages/client/file-upload/src/client/contract.ts:7','snippet':'pub type FileUploadBody = BlobReadableStream;'},
            {'generated_file':'types.generated.rs','generated_lines':'18-21','source':'packages/client/file-upload/src/client/contract.ts:16-54','snippet':'pub struct FileUploadService { /* empty */ }'},
            {'generated_file':'types.generated.rs','generated_lines':'158-159','source':'packages/client/file-upload/src/types.ts:39','snippet':'pub type FileUploadReceiptId = Branded;'},
            {'generated_file':'types.generated.rs','generated_lines':'254-255','source':'packages/client/ui-agent-preset/src/client/guide-locales.ts','snippet':'pub type PresetGuideKey = KeyofTypeofGuideEn;'},
            {'generated_file':'functions.generated.rs','generated_lines':'6-8 and 162-164','source':'multiple apply functions','snippet':'duplicate pub fn apply(...) -> () { todo!(...) } definitions'},
        ],
        'semantic_pattern_scan': scans,
        'oracle_tests': {'test_files': total_test_files, 'spec_files': total_spec_files, 'expected_fixture_files': total_expected_files, 'test_bytes': total_test_bytes},
        'recorded_session_snapshots': {'relevant_scenarios': len(snapshot_rows), 'files': sum(x['files'] for x in snapshot_rows), 'bytes': sum(x['bytes'] for x in snapshot_rows), 'scenarios': snapshot_rows},
    }

    unhandled = [
        {
            'id': 'SKEL-FLAT-NAME-COLLISIONS', 'severity': 'critical', 'category': 'skeleton/rendering gap',
            'count': duplicate_function_extra + duplicate_type_extra,
            'summary': f'Flat generated Rust emits {duplicate_function_extra} extra duplicate function definitions and {duplicate_type_extra} extra duplicate type definitions; the largest collision is apply x{duplicate_functions.get("apply",0)}.',
            'pipeline_evidence': ['rust/tools/ts2rust-skeleton.mjs:114-127 concatenates every declaration into single flat outputs', 'rust/tools/ts2rust-skeleton.mjs:121 records only declaration names, not source-qualified identities'],
            'examples': [{'name': 'apply', 'definitions': duplicate_functions.get('apply',0)}, {'name': 'Config', 'type_definitions': duplicate_types.get('Config',0)}],
            'strengthening': 'Emit per-crate/per-module namespaces or source-qualified modules and detect duplicate public identifiers as a hard validation error.'
        },
        {
            'id': 'SKEL-VARIABLES-OMITTED', 'severity': 'critical', 'category': 'skeleton/rendering gap',
            'count': aggregate['variable_statements'],
            'summary': f'All {aggregate["variable_statements"]} top-level variable statements / initializers are absent from functions/types skeletons, including stores, locale dictionaries, service definitions, constants, and at least {aggregate["variable_callable_initializers"]} direct callable initializers.',
            'pipeline_evidence': ['rust/tools/ts2rust-extract.mjs:121-122 captures variable initializers in IR', 'rust/tools/ts2rust-skeleton.mjs:99-107 only renders FunctionDeclaration and has a VariableStatement branch that returns null; extracted kind is emitted as FirstStatement by the TypeScript enum alias'],
            'examples': [x['evidence'][0] for x in [scans['localization_or_assets']] if x['evidence']] + [{'path':'packages/client/ui-schedule/src/client/editor-store.ts','line':None,'snippet':'editorActions object literal is present in IR but no skeleton item is generated'}],
            'strengthening': 'Materialize variable statements as Rust statics/consts/factory functions with explicit source provenance; split callable variables from data tables.'
        },
        {
            'id': 'SKEL-CLASS-LIFECYCLE-OMITTED', 'severity': 'critical', 'category': 'skeleton/rendering gap',
            'count': aggregate['classes'],
            'summary': f'{aggregate["classes"]} classes and {aggregate["class_method_members"]} class constructor/member functions are extracted but no impl/trait/lifecycle skeleton is emitted.',
            'pipeline_evidence': ['rust/tools/ts2rust-extract.mjs:119-120 extracts class members and bodies', 'rust/tools/ts2rust-skeleton.mjs:116-122 emits only interfaces/enums/aliases/functions and never consumes ClassDeclaration'],
            'examples': scans['class_declarations']['evidence'][:4],
            'strengthening': 'Generate structs plus impl blocks/trait impl skeletons, preserving constructor initialization, disposal and inheritance/injected-service relationships.'
        },
        {
            'id': 'SKEL-INTERFACE-METHODS-DROPPED', 'severity': 'critical', 'category': 'skeleton/rendering gap',
            'count': aggregate['interface_nonproperty_members'],
            'summary': f'{aggregate["interface_nonproperty_members"]} non-property interface members (methods/accessors/signatures) are dropped because interface rendering keeps only PropertySignature; {empty_struct_count} emitted structs are empty.',
            'pipeline_evidence': ['rust/tools/ts2rust-skeleton.mjs:59-60 skips every member whose kind is not PropertySignature', 'rust/tools/ts2rust-skeleton.mjs:56-68 renders interfaces exclusively as serde data structs'],
            'examples': [{'path':'packages/client/file-upload/src/client/contract.ts','line':25,'snippet':'FileUploadService is a method-bearing service contract but renders as an empty struct'}],
            'strengthening': 'Split data interfaces from service interfaces; render method-bearing interfaces as Rust traits with exact async/error semantics.'
        },
        {
            'id': 'SKEL-TYPE-ALGEBRA-ERASED', 'severity': 'critical', 'category': 'semantic conversion risk / rendering gap',
            'count': len(all_supported),
            'summary': f'Type translation is syntactic string rewriting: {alias_categories["union"]} union aliases, {alias_categories["intersection"]} intersections, {alias_categories["mixed union/intersection"]} mixed union/intersections, {alias_categories["keyof/typeof type query"]} keyof/typeof queries, {alias_categories["indexed access"]} indexed accesses, and {len(generic_function_declarations)+len(generic_type_declarations)} generic declarations are mechanically erased or concatenated.',
            'pipeline_evidence': ['rust/tools/ts2rust-skeleton.mjs:30-53 rewrites types with regular expressions and strips generic arguments', 'rust/tools/ts2rust-skeleton.mjs:89-97 renders non-literal aliases as a single Rust type alias'],
            'examples': list(alias_examples.values())[:8],
            'strengthening': 'Use the TypeScript checker/type AST, represent union/intersection/keyof/indexed/generic types in explicit IR, and fail closed for unsupported type algebra.'
        },
        {
            'id': 'PIPE-CSS-ASSETS-EXCLUDED', 'severity': 'high', 'category': 'pipeline coverage gap',
            'count': len(all_excluded),
            'summary': f'{len(all_excluded)} of {len(all_assigned)} assigned lane files ({round(100*len(all_excluded)/len(all_assigned),2)}%) are excluded before extraction because the bundle accepts only ts/tsx/js/mjs. All 87 are CSS module assets needed to reproduce UI spacing, layout, motion, and visual states.',
            'pipeline_evidence': ['rust/tools/ts2rust_bundle.py:50 filters files with x.endswith((\'.ts\', \'.tsx\', \'.js\', \'.mjs\'))'],
            'examples': [{'path': x, 'line': None, 'snippet': 'assigned but excluded'} for x in all_excluded[:8]],
            'strengthening': 'Add a deterministic CSS-module extraction artifact (class names, declarations, cascade/media/animation metadata) and wire it into GPUI theme/layout conversion.'
        },
        {
            'id': 'EXTRACT-REEXPORTS-OPAQUE', 'severity': 'high', 'category': 'extractor coverage gap',
            'count': aggregate['export_declarations'] + aggregate['export_assignments'],
            'summary': f'{aggregate["export_declarations"]} export declarations/re-exports and {aggregate["export_assignments"]} export assignments are present only as raw text; exported names and module graph edges are not normalized.',
            'pipeline_evidence': ['rust/tools/ts2rust-extract.mjs:109-127 records a generic declaration object but only specializes interfaces/aliases/enums/functions/classes/variables/modules', 'rust/tools/ts2rust-extract.mjs:127 appends declaration.name or kind without resolving export specifiers'],
            'examples': [{'path': p, 'line': None, 'snippet': 'contains ExportDeclaration/ExportAssignment in IR'} for p in sorted({f['path'] for f in ir['files'] for d in f['declarations'] if d['kind'] in {'ExportDeclaration','ExportAssignment'}})[:6]],
            'strengthening': 'Extract export specifier arrays, export-from module specifiers, defaults, and star exports into first-class IR edges.'
        },
        {
            'id': 'EXTRACT-NO-POSITIONS-OR-FAILURE-RECORDS', 'severity': 'high', 'category': 'extractor coverage gap',
            'count': len(ir['files']),
            'summary': 'IR entries have no line/column ranges and extraction has no per-file/per-node failure records; text extraction failures are converted to empty strings, making silent partial extraction indistinguishable from absent syntax.',
            'pipeline_evidence': ['rust/tools/ts2rust-extract.mjs:24-26 catches getText errors and returns an empty string', 'rust/tools/ts2rust-extract.mjs:103 creates file records without position or diagnostics fields'],
            'examples': [{'path':'rust/tools/ts2rust-extract.mjs','line':23,'snippet':'catch { return \'\' }'}],
            'strengthening': 'Record source spans, parser diagnostics, unsupported node kinds, and hard/soft extraction failures; make the bundle fail on unreadable or unparsed input.'
        },
        {
            'id': 'JSX-EXPRESSION-SEMANTICS-OPAQUE', 'severity': 'high', 'category': 'skeleton/rendering gap',
            'count': jsx_counts['expressions_with_embedded_jsx_text'],
            'summary': f'JSX map preserves {skel["jsxRoots"]} roots and {jsx_counts["element_nodes"]} element nodes, but {jsx_counts["expression_nodes"]} expression nodes remain raw TypeScript text; {jsx_counts["expressions_with_embedded_jsx_text"]} contain embedded nested JSX and {jsx_counts["spread_props"]} spread props are opaque.',
            'pipeline_evidence': ['rust/tools/ts2rust-extract.mjs:61 stores JSX expressions as raw text', 'rust/tools/ts2rust-extract.mjs:45-47 records spread attributes only as spread markers'],
            'examples': jsx_nested_examples,
            'strengthening': 'Recursively parse JSX embedded in expressions, represent conditionals/map callbacks structurally, and extract event-handler identities separately from render shape.'
        },
        {
            'id': 'SKEL-NO-VALIDATION-GATE', 'severity': 'high', 'category': 'pipeline quality gate gap',
            'count': 1,
            'summary': 'The bundle writer performs no rustfmt, compilation-parse, duplicate-identifier, unsupported-construct, or oracle-fixture validation after rendering.',
            'pipeline_evidence': ['rust/tools/ts2rust_bundle.py:59-70 invokes extraction/rendering and writes the manifest without a validation step'],
            'examples': [{'path':'/tmp/ts2rust-validation-ui-settings-workspace/functions.generated.rs','line':None,'snippet':'1075 todo! bodies and duplicate flat identifiers are accepted without diagnostics'}],
            'strengthening': 'Add a machine-readable validation report as a required artifact: syntax parse, duplicate symbols, unresolved type constructors, unsupported constructs, and oracle coverage.'
        },
    ]

    semantic_risks = [
        {
            'id': 'RISK-SERDE-WIRE-SHAPE', 'severity': 'critical', 'area': 'serde shape / process-wire boundary',
            'evidence': scans['wire_serialization_validation']['evidence'][:5],
            'counts': scans['wire_serialization_validation'],
            'analysis': 'RemoteResult, JSON parse/stringify, upload/download DTOs and validation functions are converted to serde-derived structs or serde_json::Value without preserving tagged unions, exact optional/null distinction, unknown-field policy, or error channels. FileUploadService renders empty even though it is the wire-facing service contract.',
            'required_oracle': 'Round-trip fixture pairs from file-upload HTTP/client tests and typed wire goldens for each RemoteResult success/error shape.'
        },
        {
            'id': 'RISK-ASYNC-STREAMS-WORKERS', 'severity': 'critical', 'area': 'async streams / workers / cancellation',
            'evidence': scans['streams_workers_network']['evidence'][:6],
            'counts': scans['streams_workers_network'],
            'analysis': 'ReadableStream, browser Worker, XMLHttpRequest progress events, fetch and abort signal behavior have no direct GPUI/Rust equivalent. rustType unwraps Promise and does not model backpressure, cancellation, progress ordering, or worker-message serialization.',
            'required_oracle': 'Scripted upload/download progress and abort ordering traces from packages/client/file-upload/tests.'
        },
        {
            'id': 'RISK-PLUGIN-EFFECT-LIFECYCLE', 'severity': 'critical', 'area': 'plugin registration effects / lifecycle',
            'evidence': scans['plugin_registration_effects']['evidence'][:6],
            'counts': scans['plugin_registration_effects'],
            'analysis': 'Hundreds of ctx.effect/on/inject and register calls encode plugin wiring, service lifetime and disposal ordering. They occur inside function bodies or class methods that are either todo! or omitted, so mechanical skeletons do not expose the registration graph.',
            'required_oracle': 'Plugin startup fixture that lists registrations/disposers per browser/client plugin test.'
        },
        {
            'id': 'RISK-CLASS-SERVICE-STATE', 'severity': 'critical', 'area': 'class lifecycle/disposal and mutable state',
            'evidence': scans['class_declarations']['evidence'][:6] + scans['lifecycle_disposal_timers_listeners']['evidence'][:3],
            'counts': scans['lifecycle_disposal_timers_listeners'],
            'analysis': 'Classes implement services/controllers/stores and own timers, listeners, aborts, maps and disposal state. Extracted class bodies are present in IR, but no Rust impl skeleton or ownership/drop plan is generated.',
            'required_oracle': 'Lifecycle leak/cancellation tests and deterministic dispose-order traces for representative controllers.'
        },
        {
            'id': 'RISK-TYPE-IDENTITY-BRANDS', 'severity': 'high', 'area': 'branded/opaque types and type identity',
            'evidence': scans['branded_or_opaque_types']['evidence'],
            'counts': scans['branded_or_opaque_types'],
            'analysis': 'Branded ids erase to an unresolved Branded alias in generated Rust. TypeScript type identity, literal keys, keyof/typeof and indexed access types are collapsed or concatenated, losing compile-time domain boundaries.',
            'required_oracle': 'Compile-fail/pass type examples translated into Rust newtype and serde invariant tests.'
        },
        {
            'id': 'RISK-EVENT-DISCRIMINATORS', 'severity': 'high', 'area': 'event maps / discriminated unions',
            'evidence': scans['event_maps_and_discriminators']['evidence'],
            'counts': scans['event_maps_and_discriminators'],
            'analysis': 'Event map lookups and slash-separated discriminator strings need exact serde tagging and exhaustive handling. Literal unions become enums in a few simple cases, but object unions and indexed event payload types do not.',
            'required_oracle': 'Golden event payloads for analytics/session/slot events, including unknown discriminator behavior.'
        },
        {
            'id': 'RISK-UI-RENDER-LOCALE-ASSET', 'severity': 'high', 'area': 'JSX/render behavior, localization and assets',
            'evidence': scans['localization_or_assets']['evidence'][:5] + [{'path':'packages/client/ui-agent-preset/src/client/AgentPresetLabel.module.css','line':1,'snippet':'representative assigned CSS module excluded by pipeline'}],
            'counts': scans['localization_or_assets'],
            'analysis': 'Render trees are structurally mapped, but expressions, event handlers, conditional rendering, CSS modules, locale interpolation/plural selection and assets are not executable conversion artifacts. Locale dictionaries are variable initializers omitted from skeletons.',
            'required_oracle': 'Small DOM snapshot matrices for representative components in English and Chinese plus CSS class/layout fixtures.'
        },
        {
            'id': 'RISK-BROWSER-PERSISTENCE', 'severity': 'high', 'area': 'browser persistence formats',
            'evidence': scans['browser_persistence']['evidence'][:6],
            'counts': scans['browser_persistence'],
            'analysis': 'localStorage JSON formats are user-visible durable state. Type shape extraction does not version these formats, define migration behavior, or preserve corruption/quota failure behavior.',
            'required_oracle': 'Golden localStorage JSON payloads and migration/corruption fixtures for schedule recent time zones, task tab bindings, sidebar persistence and file search preferences.'
        },
        {
            'id': 'RISK-ERROR-TYPING', 'severity': 'high', 'area': 'error typing / unknown catches',
            'evidence': scans['typed_errors_and_catch']['evidence'][:6],
            'counts': scans['typed_errors_and_catch'],
            'analysis': 'TypeScript unknown catches, instanceof narrowing, stringification, coded errors and toast rendering do not map to a single Rust error type. Generated signatures use serde_json::Value or erased object types and do not expose error taxonomy.',
            'required_oracle': 'Error matrix fixture pairing thrown inputs with exact user-visible strings and wire error results.'
        },
    ]

    # CSV: one row per package / target scope.
    csv_fields = [
        'package','crate','target_scope','assigned_files','pipeline_input_files','asset_or_non_ts_files_excluded','extracted_files','missing_extracted_files','extraction_failures','assigned_file_extraction_pct','pipeline_input_extraction_pct','source_lines','source_bytes','imports','type_only_imports','export_entries','interfaces','enums','type_aliases','function_declarations','classes','class_method_members','interface_property_members','interface_nonproperty_members','variable_statements','variable_initializers','variable_callable_initializers','export_declarations','export_assignments','module_declarations','functions_rendered','function_skeleton_coverage_pct_of_function_declarations','type_blocks_rendered','component_blocks_rendered','jsx_roots','jsx_element_nodes','jsx_expression_nodes','jsx_expressions_with_embedded_jsx_text','jsx_spread_props'
    ]
    with open(ART / 'crate-unit-coverage.csv', 'w', newline='', encoding='utf-8') as f:
        w = csv.DictWriter(f, fieldnames=csv_fields)
        w.writeheader()
        for r in rows:
            w.writerow({k:r.get(k) for k in csv_fields})

    quality = {
        'schema': 'dsh-vm3-ts2rust-conversion-quality-v1',
        'generated_by': str(ART / 'analyze_pipeline.py'),
        'aggregate': global_metrics,
        'packages': rows,
        'artifact_policy': 'Compact metrics and snippets only; generated IR/skeleton temporary files were not copied into final artifacts.',
    }
    (ART / 'conversion-quality.json').write_text(json.dumps(quality, indent=2) + '\n', encoding='utf-8')
    (ART / 'unhandled-constructs.json').write_text(json.dumps({'schema':'dsh-vm3-ts2rust-unhandled-constructs-v1','lane':LANE,'baseline':head,'items':unhandled}, indent=2) + '\n', encoding='utf-8')

    oracle_plan = {
        'schema': 'dsh-vm3-oracle-fixture-plan-v1',
        'lane': LANE,
        'principles': [
            'Reuse existing TypeScript tests as oracles; do not duplicate large test files into migration artifacts.',
            'Extract compact input/output pairs for pure validation/formatting functions first.',
            'For UI, record small render/layout/localization matrices rather than relying on implementation-internal snapshots.',
            'For effects/process boundaries, record ordered event/registration/disposal/network traces.'
        ],
        'summary': {'packages': len(packages), 'test_files': total_test_files, 'spec_files': total_spec_files, 'expected_fixture_files': total_expected_files, 'test_bytes': total_test_bytes, 'recorded_snapshot_scenarios': len(snapshot_rows), 'recorded_snapshot_expected_outputs': sum(len(x['expected_outputs']) for x in snapshot_rows)},
        'priority_fixtures': [
            {'priority': 1, 'package': 'packages/client/file-upload', 'oracle_paths': ['packages/client/file-upload/tests/file-upload.client.spec.ts','packages/client/file-upload/tests/file-upload-http.host.spec.ts'], 'extract': ['successful Blob upload progress ordering','ReadableStream upload fetch fallback','abort/cancellation result','HTTP success/error RemoteResult wire JSON']},
            {'priority': 2, 'package': 'packages/client/ui-settings', 'oracle_paths': ['packages/client/ui-settings/tests/schema.client.spec.ts','packages/client/ui-settings/tests/config-form.client.spec.ts','packages/client/ui-settings/tests/config.host.spec.ts'], 'extract': ['settings schema valid/invalid payloads','config form dirty/apply/reset state transitions','host persistence round trips']},
            {'priority': 3, 'package': 'packages/client/ui-schedule', 'oracle_paths': ['packages/client/ui-schedule/tests/timing-pickers.client.spec.tsx','packages/client/ui-schedule/tests/task-tab-bindings.client.spec.ts','packages/client/ui-schedule/tests/session-schedule-shared.client.spec.tsx'], 'extract': ['timezone/recent-time-zone localStorage payloads','task-tab binding migration and corruption cases','schedule creation/editing UI state transitions']},
            {'priority': 4, 'package': 'packages/client/ui-workspace', 'oracle_paths': ['packages/client/ui-workspace/tests/workspaces-service.client.spec.ts','packages/client/ui-workspace/tests/session-context-menu.client.spec.tsx'], 'extract': ['workspace service operation ordering','context-menu enablement and invocation outcomes']},
            {'priority': 5, 'package': 'packages/client/ui-sidebar-right', 'oracle_paths': ['packages/client/ui-sidebar-right/tests/stores.client.spec.ts','packages/client/ui-sidebar-right/tests/service.client.spec.ts'], 'extract': ['store reducer transitions','sidebar persistence golden JSON','service registration/disposal order']},
            {'priority': 6, 'package': 'packages/client/ui-agent-preset', 'oracle_paths': ['packages/client/ui-agent-preset/tests/locales.client.spec.ts','packages/client/ui-agent-preset/tests/components.client.spec.tsx','packages/client/ui-agent-preset/tests/section-store.client.spec.ts'], 'extract': ['English/Chinese locale key parity','small component render snapshots','preset section/seat state transitions']},
        ],
        'recorded_session_snapshots': snapshot_rows,
        'per_package': test_rows,
    }
    (ART / 'oracle-fixture-plan.json').write_text(json.dumps(oracle_plan, indent=2) + '\n', encoding='utf-8')

    def mdcell(value):
        return str(value).replace('|', '\\|').replace('\n', '<br>')

    # Markdown semantic risk register.
    lines = [
        '# Semantic conversion risks — ui-settings-workspace', '',
        f'Baseline `{head}`; generated by `{ART / "analyze_pipeline.py"}` from `{COMMAND}`.', '',
        '| id | severity | area | exact scan evidence | risk | required oracle evidence |',
        '|---|---|---|---|---|---|'
    ]
    for r in semantic_risks:
        ev = '<br>'.join(f"`{e['path']}:{e['line']}` {e['snippet']}" for e in r['evidence'][:5] if e.get('line')) or 'no direct line evidence'
        counts = f"{r['counts']['matching_lines']} matching lines / {r['counts']['matching_files']} files"
        lines.append(f"| {mdcell(r['id'])} | {mdcell(r['severity'])} | {mdcell(r['area'])} | {mdcell(counts + '<br>' + ev)} | {mdcell(r['analysis'])} | {mdcell(r['required_oracle'])} |")
    lines += ['', '## Cross-cutting pipeline evidence', '',
        '- `rust/tools/ts2rust-skeleton.mjs:30-53`: type conversion is regular-expression string rewriting.', 
        '- `rust/tools/ts2rust-skeleton.mjs:56-68`: interfaces become serde structs, not service traits.', 
        '- `rust/tools/ts2rust-skeleton.mjs:99-107`: only function declarations render; variable statements are effectively omitted.', 
        '- `rust/tools/ts2rust-extract.mjs:24-26`: extraction errors in node text become empty strings.', 
        '- `rust/tools/ts2rust_bundle.py:50`: CSS files assigned to the lane are filtered out before extraction.']
    (ART / 'semantic-conversion-risks.md').write_text('\n'.join(lines) + '\n', encoding='utf-8')

    # Concise README report.
    pct_extracted_assigned = round(100*len(ir['files'])/len(all_assigned),2)
    pct_input_extracted = round(100*len(ir['files'])/len(all_supported),2)
    top_largest = sorted(rows, key=lambda x: x['source_lines'], reverse=True)[:6]
    md = f"""# TS2RUST conversion-quality report — `ui-settings-workspace`

## Verdict

**Status: complete-with-gaps.** The deterministic pipeline ran successfully and extracted every TypeScript/TSX file it accepted, but it is **not yet a reliable conversion pipeline for this UI/settings/workspace lane**. It is currently a useful inventory/transcription aid with critical rendering and semantic gaps: flat duplicate Rust identifiers, omitted classes/service methods/variables, lossy type algebra, excluded CSS assets, opaque JSX expressions, no extraction diagnostics/source spans, and no validation gate.

## Exact validation setup

- Rewrite baseline: `{head}` (required baseline `4e26708c6b`).
- Oracle checkout: `/Users/devin/repos/deepseek-harness`.
- TypeScript resolver: baseline `rust/tools/ts2rust-extract.mjs:5,14-15` uses `createRequire` anchored at the oracle `package.json`; `/Users/devin/repos/deepseek-harness-gpui/node_modules/typescript` was absent and was **not** recreated.
- Command, run from `/Users/devin/repos/deepseek-harness-gpui`:
  ```sh
  {COMMAND}
  ```
- Result: exit status `0`; stderr/stdout summary: `565 files`, `503 interfaces`, `0 enums`, `431 aliases`, `1075 functions`, `444 jsx roots`.
- Temporary bundle inspected at `/tmp/ts2rust-validation-ui-settings-workspace` and removed after report generation.

## Coverage and denominators

- Lane packages/crates/target scopes: **{len(packages)}**.
- Assigned files in `rust/migration/lanes.json`: **{len(all_assigned)}** across **{sum(p.get('loc',0) for p in packages)} declared LOC**.
- Pipeline input after extension filtering: **{len(all_supported)}**; excluded assigned files: **{len(all_excluded)}** (**{round(100*len(all_excluded)/len(all_assigned),2)}%**, all `.css`).
- IR extracted files: **{len(ir['files'])}** / **{len(all_assigned)}** assigned (**{pct_extracted_assigned}%**) and **{len(ir['files'])}** / **{len(all_supported)}** pipeline inputs (**{pct_input_extracted}%**).
- Manifest/IR/skeleton source sets are internally consistent: `{manifest['files'] == sorted(dict.fromkeys(all_supported))}` / `{ir_set == manifest_set}` / `{len(skel['sources']) == len(ir['files'])}`.
- Source volume represented in IR: **{aggregate['source_lines']} lines**, **{aggregate['source_bytes']} bytes**, **{aggregate['imports']} imports** (**{aggregate['type_only_imports']} type-only**), **{aggregate['export_entries']} export entries**.
- Extracted declarations: **{all_decl_kind['InterfaceDeclaration']} interfaces**, **{all_decl_kind['TypeAliasDeclaration']} type aliases**, **{all_decl_kind['FunctionDeclaration']} function declarations**, **{all_decl_kind['ClassDeclaration']} classes**, **{all_decl_kind['VariableStatement']} variable statements**, **{all_decl_kind['ExportDeclaration']} export declarations**, **{all_decl_kind['ExportAssignment']} export assignments**, **{all_decl_kind['ModuleDeclaration']} module declarations**.
- Oracle evidence available in package-local tests: **{total_test_files} test-tree files**, including **{total_spec_files} specs** and **{total_expected_files} expected-fixture files**. Recorded-session oracle inventory additionally includes **{len(snapshot_rows)} relevant web scenarios** with **{sum(len(x["expected_outputs"]) for x in snapshot_rows)} expected-output files**.

## Largest target scopes by extracted source lines

| package | crate | target scope | lines | files extracted/input | JSX roots |
|---|---|---|---:|---:|---:|
"""
    for r in top_largest:
        md += f"| `{r['package']}` | `{r['crate']}` | `{r['target_scope']}` | {r['source_lines']} | {r['extracted_files']}/{r['pipeline_input_files']} | {r['jsx_roots']} |\n"
    md += f"""
## Critical objective findings

1. **Generated Rust is not namespace-safe.** Flat output contains **{duplicate_function_extra} duplicate extra function definitions** across **{len(duplicate_functions)} duplicated names** (`apply` appears **{duplicate_functions.get('apply',0)}** times) and **{duplicate_type_extra} duplicate extra type definitions** across **{len(duplicate_types)} duplicated type names** (`Config` appears **{duplicate_types.get('Config',0)}** times). Evidence: `rust/tools/ts2rust-skeleton.mjs:114-127` concatenates every file into flat output.
2. **All variables/data tables are absent from skeletons.** **{aggregate['variable_statements']} variable statements** / initializers are captured in IR but none are represented as conversion units. These include locale dictionaries, stores, action objects, constants, and **{aggregate['variable_callable_initializers']} direct callable initializers**. Evidence: extraction at `rust/tools/ts2rust-extract.mjs:121-122`; rendering logic at `rust/tools/ts2rust-skeleton.mjs:99-107`.
3. **Class/service lifecycle is absent.** **{aggregate['classes']} classes** and **{aggregate['class_method_members']} class constructor/method members** are extracted but produce no Rust `impl`, trait, ownership, or drop skeleton. Examples include `packages/client/file-upload/src/client/runtime.ts:164`, `packages/client/file-upload/src/index.ts:58`, and `packages/client/ui-agent-preset/src/client/seat-store.ts:65`.
4. **Service contracts collapse.** **{aggregate['interface_nonproperty_members']} non-property interface members** are dropped; **{empty_struct_count} generated structs are empty**. `FileUploadService` in `packages/client/file-upload/src/client/contract.ts:16-54` becomes an empty struct because `rust/tools/ts2rust-skeleton.mjs:59-60` only keeps `PropertySignature`.
5. **Type conversion is materially lossy.** Under the deterministic first-match shape classifier in `analyze_pipeline.py`, alias shapes include **{alias_categories['union']} unions**, **{alias_categories['intersection']} intersections**, **{alias_categories['mixed union/intersection']} mixed union/intersections**, **{alias_categories['keyof/typeof type query']} keyof/typeof queries**, **{alias_categories['indexed access']} indexed accesses**, **{alias_categories['function type']} function types**, and **{len(generic_function_declarations)+len(generic_type_declarations)} generic declarations**. Example output degenerates `Blob | ReadableStream<Uint8Array>` to `BlobReadableStream`, `Branded<'file-upload-receipt-id'>` to `Branded`, and `keyof typeof guideEn` to `KeyofTypeofGuideEn` (see `types.generated.rs` observations encoded in `conversion-quality.json`; temporary generated file removed). Generated output contains **373 remaining `pub type` aliases**, **58 literal-union `pub enum`s**, and **503 `pub struct`s**.
6. **UI conversion evidence is incomplete.** The lane has **{skel['jsxRoots']} JSX roots**, **{jsx_counts['element_nodes']} element nodes**, **{jsx_counts['expression_nodes']} expression nodes**, **{jsx_counts['expressions_with_embedded_jsx_text']} expression nodes containing embedded JSX as raw text**, and **{jsx_counts['spread_props']} spread props**. Separately, **87 assigned CSS modules** are excluded before extraction by `rust/tools/ts2rust_bundle.py:50`.
7. **Extraction is not diagnostically robust.** No source spans or extraction failure records exist; `rust/tools/ts2rust-extract.mjs:24-26` converts text extraction failure to an empty string. Export declarations/re-exports (**{aggregate['export_declarations']}**) and export assignments (**{aggregate['export_assignments']}**) remain raw opaque declarations.
8. **No validation gate.** `rust/tools/ts2rust_bundle.py:59-70` only invokes extraction/rendering and writes a manifest; it does not parse Rust output, detect duplicates, classify unsupported constructs, or link oracle fixtures.

## Recommended strengthening order

1. Add a machine-readable validation artifact and fail the bundle on duplicate identifiers, unsupported type algebra, omitted declaration classes, missing files, and parse/extraction diagnostics.
2. Emit source-spanned, module-qualified IR; normalize imports/re-exports/exports and include first-class variable/class members.
3. Split type generation into serde data structs, service traits, typestate/newtype brands, algebraic enums, and explicitly unsupported type nodes.
4. Render per-crate/per-module outputs rather than one flat file; include variable/static/store/action conversion units and class impl/drop skeletons.
5. Add a CSS-module/locale/asset extraction artifact and structural JSX expression extraction.
6. Bind every generated unit to compact TypeScript oracle fixtures before manual porting; start with the priority fixtures in `oracle-fixture-plan.json`.

## Artifacts

- `conversion-quality.json`: aggregate and per-package machine-readable metrics.
- `crate-unit-coverage.csv`: one row per package/target scope.
- `unhandled-constructs.json`: severity-ranked extractor/skeleton gaps with pipeline evidence.
- `semantic-conversion-risks.md`: concrete semantic risk register tied to source paths/lines.
- `oracle-fixture-plan.json`: compact reusable oracle/fixture plan.
- `analyze_pipeline.py`: reproducible analysis script used to generate these artifacts.

Full IR and generated skeletons were intentionally not copied here because they are large and ephemeral.
"""
    (ART / 'README.md').write_text(md, encoding='utf-8')

    structured = {
        'lane': LANE,
        'status': 'complete-with-gaps',
        'summary': f'Validated baseline {head}: pipeline ran successfully and extracted 565/565 accepted TS/TSX inputs, but only 565/652 assigned files because 87 CSS assets are filtered out. Critical conversion gaps remain: {duplicate_function_extra + duplicate_type_extra} duplicate flat definitions, {aggregate["variable_statements"]} omitted variable statements, {aggregate["classes"]} omitted classes, {aggregate["interface_nonproperty_members"]} dropped interface methods, lossy type algebra, opaque JSX expressions, no diagnostics/source spans, and no validation gate. Oracle evidence inventory: {total_test_files} test-tree files ({total_spec_files} specs).',
        'artifacts': [str(ART / x) for x in ['README.md','conversion-quality.json','crate-unit-coverage.csv','unhandled-constructs.json','semantic-conversion-risks.md','oracle-fixture-plan.json','analyze_pipeline.py','structured-output.json']],
        'critical_findings': 'Pipeline is deterministic and internally complete for accepted inputs, but not conversion-safe for this lane. See unhandled-constructs.json critical/high items SKEL-FLAT-NAME-COLLISIONS, SKEL-VARIABLES-OMITTED, SKEL-CLASS-LIFECYCLE-OMITTED, SKEL-INTERFACE-METHODS-DROPPED, SKEL-TYPE-ALGEBRA-ERASED, PIPE-CSS-ASSETS-EXCLUDED.'
    }
    (ART / 'structured-output.json').write_text(json.dumps(structured, indent=2) + '\n', encoding='utf-8')
    print(json.dumps({'status':'ok','artifacts':str(ART),'rows':len(rows),'assigned':len(all_assigned),'ir':len(ir['files'])}, indent=2))

if __name__ == '__main__':
    main()
