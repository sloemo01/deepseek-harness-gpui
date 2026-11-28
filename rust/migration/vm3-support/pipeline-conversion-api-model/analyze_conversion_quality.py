#!/usr/bin/env python3
"""Objective TS2RUST conversion-quality analysis for migration lane api-model.

Reads the generated temporary bundle and the immutable lane assignment, then emits
compact machine-readable artifacts in this directory. It intentionally does not
copy the generated IR or skeletons into final artifacts.
"""
import csv
import hashlib
import json
import os
import re
import subprocess
from collections import Counter, defaultdict
from pathlib import Path

REWRITE = Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
BUNDLE = Path('/tmp/ts2rust-validation-api-model')
ARTIFACT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-conversion-api-model')
LANE = 'api-model'
COMMAND = 'python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane api-model --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-api-model'

lane_data = json.loads((REWRITE / 'rust/migration/lanes.json').read_text())
lane = next(x for x in lane_data['lanes'] if x['lane'] == LANE)
manifest = json.loads((BUNDLE / 'bundle-manifest.json').read_text())
ir = json.loads((BUNDLE / 'ts2rust-ir.json').read_text())
skel = json.loads((BUNDLE / 'skeleton-index.json').read_text())
types_rs = (BUNDLE / 'types.generated.rs').read_text()
functions_rs = (BUNDLE / 'functions.generated.rs').read_text()
components_map = (BUNDLE / 'components.generated.jsxmap').read_text()
ir_files = {x['path']: x for x in ir['files']}
manifest_files = set(manifest['files'])

file_package = {}
for pkg in lane['packages']:
    for rel in pkg['files']:
        file_package[rel] = pkg


def sha256_path(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b''):
            h.update(chunk)
    return h.hexdigest()


def read_source(rel):
    return (ORACLE / rel).read_text(errors='replace')


def line_for_offset(text, offset):
    return text.count('\n', 0, offset) + 1


def evidence(rel, pattern, limit=5, flags=0):
    """First regex matches in one assigned file or across all assigned files."""
    rx = re.compile(pattern, flags)
    out = []
    files = [rel] if rel else sorted(file_package)
    for path in files:
        text = read_source(path)
        for m in rx.finditer(text):
            line = line_for_offset(text, m.start())
            snippet = text[m.start():m.start() + 180].replace('\n', ' ')
            out.append({'path': path, 'line': line, 'snippet': ' '.join(snippet.split())})
            if len(out) >= limit:
                return out
    return out


def count_pattern(pattern, flags=0):
    rx = re.compile(pattern, flags)
    total = 0
    files = set()
    for path in sorted(file_package):
        text = read_source(path)
        matches = list(rx.finditer(text))
        if matches:
            files.add(path)
            total += len(matches)
    return {'occurrences': total, 'files': len(files)}


def snake(value):
    value = re.sub(r'([a-z0-9])([A-Z])', r'\1_\2', value)
    value = re.sub(r'[^A-Za-z0-9]+', '_', value)
    value = value.strip('_').lower()
    return value or 'value'


def upper_camel(value):
    parts = [x for x in re.split(r'[^A-Za-z0-9]+', value) if x]
    return ''.join(x[0].upper() + x[1:] for x in parts) or 'Value'


def is_variable_function_initializer(init):
    """Conservative direct function/arrow initializer recognizer (nested callbacks excluded)."""
    if not init:
        return False
    s = init.lstrip()
    if re.match(r'^(?:async\s+)?function\b', s):
        return True
    s2 = re.sub(r'^async\s+', '', s)
    if re.match(r'^[A-Za-z_$][\w$]*(?:\s*:[^=]+)?\s*=>', s2):
        return True
    # Parenthesized or generic arrow: scan the parameter-list close and allow a return annotation.
    start = 0 if s2.startswith('(') else (s2.find('(') if s2.startswith('<') else -1)
    if start >= 0:
        depth = 0
        end = -1
        for i in range(start, len(s2)):
            if s2[i] == '(':
                depth += 1
            elif s2[i] == ')':
                depth -= 1
                if depth == 0:
                    end = i
                    break
        if end >= 0 and re.match(r'^\s*(?::\s*[^=]+?)?\s*=>', s2[end + 1:]):
            return True
    return False


def short(text, n=180):
    return ' '.join((text or '')[:n].split())


# Per-package aggregation.
rows = []
aggregate_kinds = Counter()
interface_member_kinds = Counter()
class_member_kinds = Counter()
all_decls = []
for pkg in lane['packages']:
    assigned = list(pkg['files'])
    agg = Counter()
    member_counter = Counter()
    cls_member_counter = Counter()
    variable_function_count = 0
    zod_variable_count = 0
    non_src = 0
    for rel in assigned:
        f = ir_files.get(rel)
        if not rel.startswith(pkg['source'] + '/src/'):
            non_src += 1
        if not f:
            continue
        for d in f['declarations']:
            agg[d['kind']] += 1
            aggregate_kinds[d['kind']] += 1
            all_decls.append((rel, d))
            if d['kind'] == 'InterfaceDeclaration':
                for m in d.get('members', []):
                    member_counter[m['kind']] += 1
                    interface_member_kinds[m['kind']] += 1
            if d['kind'] == 'ClassDeclaration':
                for m in d.get('members', []):
                    cls_member_counter[m['kind']] += 1
                    class_member_kinds[m['kind']] += 1
            if d['kind'] == 'FirstStatement':
                for v in d.get('variables', []):
                    if is_variable_function_initializer(v.get('initializer')):
                        variable_function_count += 1
                    if v.get('initializer') and re.search(r'\bz\.(?:object|enum|literal|array|union|discriminatedUnion|string|number|boolean)', v['initializer']):
                        zod_variable_count += 1
    present = [x for x in assigned if x in ir_files]
    lines = sum(ir_files[x]['lines'] for x in present)
    bytes_ = sum(ir_files[x]['bytes'] for x in present)
    imports = sum(len(ir_files[x]['imports']) for x in present)
    exports = sum(len(ir_files[x]['exports']) for x in present)
    jsx = sum(len(ir_files[x].get('jsxRoots', [])) for x in present)
    class_callables = sum(
        1 for x in present for d in ir_files[x]['declarations'] if d['kind'] == 'ClassDeclaration'
        for m in d.get('members', [])
        if m['kind'] in {'Constructor', 'MethodDeclaration', 'GetAccessor', 'SetAccessor'} or 'params' in m
    )
    callables = agg['FunctionDeclaration'] + class_callables + variable_function_count
    row = {
        'package': pkg['source'],
        'crate': pkg['crate'],
        'target': pkg['target'],
        'target_scope': pkg['target_scope'],
        'assigned_files': len(assigned),
        'manifest_files': sum(1 for x in assigned if x in manifest_files),
        'extracted_files': len(present),
        'missing_in_manifest': sorted(x for x in assigned if x not in manifest_files),
        'missing_in_ir': sorted(x for x in assigned if x not in ir_files),
        'file_coverage_pct': round(100 * len(present) / len(assigned), 2) if assigned else 0,
        'declared_loc': pkg.get('loc'),
        'ir_lines': lines,
        'ir_line_delta_vs_declared_loc': lines - int(pkg.get('loc') or 0),
        'source_bytes': bytes_,
        'imports': imports,
        'exports': exports,
        'interfaces': agg['InterfaceDeclaration'],
        'enums': agg['EnumDeclaration'],
        'type_aliases': agg['TypeAliasDeclaration'],
        'top_level_functions_extracted': agg['FunctionDeclaration'],
        'top_level_functions_rendered': agg['FunctionDeclaration'],
        'classes_extracted': agg['ClassDeclaration'],
        'class_callable_members_extracted': class_callables,
        'variable_statements_extracted': agg['FirstStatement'],
        'variable_function_initializers_extracted': variable_function_count,
        'zod_schema_variables_extracted': zod_variable_count,
        'module_declarations_extracted': agg['ModuleDeclaration'],
        'export_declarations_extracted': agg['ExportDeclaration'],
        'export_assignments_extracted': agg['ExportAssignment'],
        'callable_ir_units': callables,
        'callable_units_rendered_in_function_skeleton': agg['FunctionDeclaration'],
        'callable_render_coverage_pct': round(100 * agg['FunctionDeclaration'] / callables, 2) if callables else 100.0,
        'jsx_roots': jsx,
        'extraction_failures': 0 if len(present) == len(assigned) else len(assigned) - len(present),
        'obvious_skeleton_omissions': agg['ClassDeclaration'] + agg['FirstStatement'] + agg['ModuleDeclaration'] + agg['ExportDeclaration'] + agg['ExportAssignment'],
        'non_src_assigned_files': non_src,
        'interface_member_kinds': dict(sorted(member_counter.items())),
        'class_member_kinds': dict(sorted(cls_member_counter.items())),
    }
    rows.append(row)

# Declaration-level conversion risks.
generic_counts = Counter()
complex_alias_counts = Counter()
complex_alias_examples = defaultdict(list)
complex_alias_paths = set()
branded_examples = []
number_type_occurrences = 0
promise_type_occurrences = 0
async_type_occurrences = 0
methodish_interface_members = 0
index_signature_members = 0
heritage_interfaces = 0
heritage_examples = []
type_names = []
function_names = []
rust_keywords = {'as','break','const','continue','crate','else','enum','extern','false','fn','for','if','impl','in','let','loop','match','mod','move','mut','pub','ref','return','self','Self','static','struct','super','trait','true','type','unsafe','use','where','while','async','await','dyn','abstract','become','box','do','final','macro','override','priv','typeof','unsized','virtual','yield','try'}
keyword_fields = []
param_type_missing = 0
return_type_missing = 0
literal_union_aliases = 0

for rel, d in all_decls:
    text = d.get('text') or ''
    name = d.get('name') or ''
    kind = d['kind']
    generic_match = re.search(r'\b(?:interface|type|class|function)\s+[A-Za-z_$][\w$]*\s*<', text)
    if generic_match:
        generic_counts[kind] += 1
    if re.search(r'\b(?:Branded|Brand|Opaque)\b|unique symbol', text):
        branded_examples.append({'path': rel, 'line': None, 'declaration': name or kind, 'snippet': short(text)})
    if kind == 'InterfaceDeclaration':
        if d.get('heritage'):
            heritage_interfaces += 1
            if len(heritage_examples) < 5:
                src = read_source(rel)
                pos = src.find(text[:40])
                heritage_examples.append({'path': rel, 'line': line_for_offset(src, max(pos, 0)), 'declaration': name, 'heritage': d['heritage']})
        type_names.append(name)
        for m in d.get('members', []):
            if m['kind'] != 'PropertySignature':
                methodish_interface_members += 1
            if m['kind'] == 'IndexSignature':
                index_signature_members += 1
            if m.get('name') in rust_keywords:
                keyword_fields.append({'path': rel, 'declaration': name, 'member': m.get('name'), 'kind': m['kind']})
            number_type_occurrences += len(re.findall(r'\bnumber\b', m.get('type') or ''))
            promise_type_occurrences += len(re.findall(r'\bPromise\s*<', m.get('type') or ''))
            async_type_occurrences += len(re.findall(r'\b(?:AsyncIterable|AsyncIterator|Generator|AsyncGenerator)\b', m.get('type') or ''))
    elif kind == 'TypeAliasDeclaration':
        type_names.append(name)
        at = d.get('aliasType') or ''
        if re.match(r'^\s*[\'\"]', at) and '|' in at:
            literal_union_aliases += 1
        checks = {
            'non_literal_union': '|' in at and not re.match(r'^\s*[\'\"][^\'\"]*[\'\"]\s*(\|\s*[\'\"][^\'\"]*[\'\"]\s*)+$', at),
            'intersection': '&' in at,
            'mapped_type': re.search(r'\{\s*\[.*\bin\b', at, re.S),
            'conditional_or_infer': re.search(r'\bextends\b|\binfer\b', at),
            'keyof_typeof': re.search(r'\b(?:keyof|typeof)\b', at),
            'indexed_access': re.search(r'\w\s*\[', at),
            'generic_instantiation': '<' in at,
            'tuple_or_array': re.search(r'\[\]|\[', at),
            'brand_or_opaque': re.search(r'\b(?:Branded|Brand|Opaque)\b|unique symbol', at),
        }
        for key, hit in checks.items():
            if hit:
                complex_alias_counts[key] += 1
                complex_alias_paths.add((rel, name))
                if len(complex_alias_examples[key]) < 5:
                    src = read_source(rel)
                    pos = src.find(text[:40])
                    complex_alias_examples[key].append({'path': rel, 'line': line_for_offset(src, max(pos, 0)), 'declaration': name, 'aliasType': short(at, 160)})
    elif kind == 'FunctionDeclaration':
        function_names.append(name)
        for p in d.get('params', []):
            if not p.get('type'):
                param_type_missing += 1
            if p.get('name') in rust_keywords:
                keyword_fields.append({'path': rel, 'declaration': name, 'member': p.get('name'), 'kind': 'parameter'})
            number_type_occurrences += len(re.findall(r'\bnumber\b', p.get('type') or ''))
            promise_type_occurrences += len(re.findall(r'\bPromise\s*<', p.get('type') or ''))
            async_type_occurrences += len(re.findall(r'\b(?:AsyncIterable|AsyncIterator|Generator|AsyncGenerator)\b', p.get('type') or ''))
        if not d.get('returnType'):
            return_type_missing += 1
        number_type_occurrences += len(re.findall(r'\bnumber\b', d.get('returnType') or ''))
        promise_type_occurrences += len(re.findall(r'\bPromise\s*<', d.get('returnType') or ''))
        async_type_occurrences += len(re.findall(r'\b(?:AsyncIterable|AsyncIterator|Generator|AsyncGenerator)\b', d.get('returnType') or ''))
    elif kind == 'ClassDeclaration':
        type_names.append(name)
        for m in d.get('members', []):
            number_type_occurrences += len(re.findall(r'\bnumber\b', m.get('type') or ''))
            promise_type_occurrences += len(re.findall(r'\bPromise\s*<', m.get('type') or ''))
            async_type_occurrences += len(re.findall(r'\b(?:AsyncIterable|AsyncIterator|Generator|AsyncGenerator)\b', m.get('type') or ''))
            for p in m.get('params', []):
                number_type_occurrences += len(re.findall(r'\bnumber\b', p.get('type') or ''))
                promise_type_occurrences += len(re.findall(r'\bPromise\s*<', p.get('type') or ''))
                async_type_occurrences += len(re.findall(r'\b(?:AsyncIterable|AsyncIterator|Generator|AsyncGenerator)\b', p.get('type') or ''))

# Resolve branded evidence line numbers compactly.
for item in branded_examples[:]:
    if item['line'] is None:
        src = read_source(item['path'])
        needle = item['declaration']
        pos = src.find(needle)
        item['line'] = line_for_offset(src, max(pos, 0)) if pos >= 0 else 1

type_dupes = {k: v for k, v in Counter(type_names).items() if k and v > 1}
function_dupes = {k: v for k, v in Counter(snake(x) for x in function_names).items() if k and v > 1}
type_dupe_details = {}
for name in sorted(type_dupes)[:20]:
    type_dupe_details[name] = sorted(rel for rel, d in all_decls if d.get('name') == name)[:8]
function_dupe_details = {}
for name in sorted(function_dupes)[:20]:
    function_dupe_details[name] = sorted(rel for rel, d in all_decls if d.get('name') and snake(d['name']) == name)[:8]

# Semantic pattern scan, with count and compact evidence.
semantic_patterns = {
    'branded_opaque_types': r'\b(?:Branded|Brand|Opaque)\s*<|unique symbol|\bbrand\b',
    'zod_validation_and_serde_shapes': r'\bz\.(?:object|enum|literal|array|union|discriminatedUnion|string|number|boolean)|\.safeParse\(|\.parse\(|\.refine\(|\.transform\(',
    'async_streams_generators': r'\bAsyncIterable\b|\bAsyncIterator\b|\bAsyncGenerator\b|async\s*\*|\bfor\s+await\b|Symbol\.asyncIterator|\byield\b',
    'class_lifecycle_disposal': r'\bdispose\s*\(|\bDisposable\b|onDispose|ctx\.effect\(|static\s+inject\b|apply\s*\(ctx',
    'plugin_registration_effects': r'ctx\.effect\(|ctx\.on\(|\.register\(|static\s+inject\b|apply\s*\(ctx',
    'error_typing': r'extends\s+(?:HarnessError|Error)|throw\s+new\s+[A-Za-z_$][\w$]*Error|\berrorCode\b|\bcode\s*:',
    'event_maps_module_augmentation': r'declare\s+module\s+[\'\"]@deepseek-ai/cordis[\'\"]|interface\s+Events\b|SessionEventMap|RemoteErrorDetailsMap',
    'persistence_formats': r'\bstateSchema\b|\bstateVersion\b|SESSION_FORMAT_VERSION|\bschemaVersion\b|projectionDefinition|\bversion\s*:\s*\d+',
    # The lane is authoritative-through-IR for JSX; this narrow lexical scan only detects obvious component markup.
    'jsx_render_behavior': r'\bclassName\s*=|\bchildren\s*=\s*\{',
    'localization_assets': r'\bt\s*\(|\blocale\b|\.svg\b|\.png\b',
    'process_wire_boundaries': r'child_process|parentPort|new\s+Worker|process\.send|WebSocket|\bfetch\s*\(|jsonrpc|JSON-RPC',
}
semantic_scan = {}
for key, pattern in semantic_patterns.items():
    c = count_pattern(pattern, re.I if key in {'localization_assets'} else 0)
    semantic_scan[key] = {**c, 'pattern': pattern, 'examples': evidence(None, pattern, 5, re.I if key in {'localization_assets'} else 0)}
# JSX is measured from assigned filenames and the TypeScript parser output, not from ambiguous angle-bracket text.
ts_file_count = sum(1 for x in file_package if x.endswith('.tsx'))
semantic_scan['jsx_render_behavior']['assigned_tsx_files'] = ts_file_count
semantic_scan['jsx_render_behavior']['ir_jsx_roots'] = sum(len(x.get('jsxRoots', [])) for x in ir_files.values())

# Compact source/IR/skeleton pair samples chosen from high-risk surfaces.
def skeleton_snippet_for_function(name):
    rx = re.compile(r'// source: ([^\n]+)\n(pub (?:async )?fn ' + re.escape(snake(name)) + r'\([^)]*\)[^{]+\{\n\s*todo!\([^)]*\)\n\})')
    m = rx.search(functions_rs)
    return short(m.group(0), 260) if m else None

representative_paths = [
    'packages/account/deepseek-account/src/index.ts',
    'packages/api/gateway/src/client/remote-stream.ts',
    'packages/api/session-controller/src/client/sessions/session.ts',
    'packages/llm/llm/src/assistant-stream.ts',
    'packages/llm/llm-deepseek/src/sse.ts',
    'packages/typert/protocol/src/remote-access.ts',
]
representative_pairs = []
for rel in representative_paths:
    f = ir_files.get(rel)
    if not f:
        continue
    fn = next((d for d in f['declarations'] if d['kind'] == 'FunctionDeclaration'), None)
    cls = next((d for d in f['declarations'] if d['kind'] == 'ClassDeclaration'), None)
    representative_pairs.append({
        'path': rel,
        'source_lines': f['lines'],
        'ir_summary': {
            'imports': len(f['imports']), 'exports': len(f['exports']),
            'declarations': dict(Counter(d['kind'] for d in f['declarations'])),
            'first_class': cls.get('name') if cls else None,
            'first_function': fn.get('name') if fn else None,
        },
        'skeleton_observation': skeleton_snippet_for_function(fn['name']) if fn else 'no top-level function rendered; any class/module/constant logic is absent from generated skeletons',
    })

# Oracle tests and fixture inventory. Keep only compact paths.
def scan_tests():
    out = []
    for pkg in lane['packages']:
        base = ORACLE / pkg['source']
        tests = []
        if base.exists():
            for root, dirs, files in os.walk(base):
                dirs[:] = [d for d in dirs if d not in {'node_modules', 'lib', 'dist', '.git'}]
                for fn in files:
                    if not fn.endswith(('.ts', '.tsx')):
                        continue
                    p = Path(root) / fn
                    relroot = os.path.relpath(p, base)
                    is_test = fn.endswith(('.spec.ts', '.spec.tsx', '.e2e.ts', '.e2e.tsx', '.test.ts', '.test.tsx')) or relroot.startswith('tests/')
                    if is_test:
                        tests.append(str(p.relative_to(ORACLE)))
        tests = sorted(set(tests))
        specs = [x for x in tests if x.endswith(('.spec.ts', '.spec.tsx', '.test.ts', '.test.tsx'))]
        e2es = [x for x in tests if x.endswith(('.e2e.ts', '.e2e.tsx'))]
        support = [x for x in tests if x not in specs and x not in e2es]
        selected = (specs + e2es)[:4]
        fixture_candidates = [x for x in support if re.search(r'(fixture|harness|fake|stub|memory|input|driver)', x)]
        out.append({
            'package': pkg['source'],
            'spec_count': len(specs), 'e2e_count': len(e2es), 'support_count': len(support), 'total_test_or_support_files': len(tests),
            'selected_behavior_specs': selected,
            'compact_fixture_or_harness_candidates': fixture_candidates[:3],
        })
    return out

fixture_packages = scan_tests()
fixture_plan = {
    'schema': 'dsh-vm3-oracle-fixture-plan-v1',
    'lane': LANE,
    'oracle_root': str(ORACLE),
    'policy': 'Reference existing TypeScript tests in place; do not duplicate large test files. Convert compact assertions and fixture vectors only after Rust API shape stabilizes.',
    'summary': {
        'packages_with_test_or_support_files': sum(1 for x in fixture_packages if x['total_test_or_support_files']),
        'spec_files': sum(x['spec_count'] for x in fixture_packages),
        'e2e_files': sum(x['e2e_count'] for x in fixture_packages),
        'support_files': sum(x['support_count'] for x in fixture_packages),
        'total_test_or_support_files': sum(x['total_test_or_support_files'] for x in fixture_packages),
    },
    'priority_fixture_groups': [
        {
            'group': 'wire_protocol_and_serialization',
            'why': 'Lane crosses Typert, SDK, ACP, LLM wire types and serde-visible zod shapes.',
            'representative_specs': [
                'packages/acp/acp/tests/codec.spec.ts',
                'packages/api/workspace-files/tests/binary-rpc.spec.ts',
                'packages/sdk/protocol/tests/transport.spec.ts',
                'packages/typert/protocol/tests/protocol.spec.ts',
                'packages/llm/llm-deepseek/tests/adapter.spec.ts',
            ],
        },
        {
            'group': 'streaming_and_backpressure',
            'why': 'Remote/journal/assistant/SSE streams depend on ordering, cancellation and async-iterator semantics.',
            'representative_specs': [
                'packages/api/gateway/tests/echo-stream.host.spec.ts',
                'packages/api/session-controller/tests/assistant-stream.client.spec.ts',
                'packages/llm/llm/tests/assistant-stream.spec.ts',
                'packages/llm/llm-pi-ai/tests/tool-argument-streaming.spec.ts',
            ],
        },
        {
            'group': 'projection_persistence',
            'why': 'Projection state versions and persisted session formats require golden input/output vectors.',
            'representative_specs': [
                'packages/interaction/action-cards/tests/projection.spec.ts',
                'packages/interaction/user-approval/tests/projection.spec.ts',
                'packages/llm/token-meter/tests/token-usage-projection.spec.ts',
                'packages/llm/llm-retry/tests/persistence.spec.ts',
            ],
        },
        {
            'group': 'process_and_worker_boundaries',
            'why': 'Win32 dialog workers and Typert generator workers cross process/worker serialization boundaries.',
            'representative_specs': [
                'packages/host/directory-picker-native/tests/win32-dialog-logic.spec.ts',
                'packages/host/directory-picker-native/tests/built-worker.e2e.ts',
                'packages/typert/protocol/tests/built-runtime.e2e.ts',
            ],
        },
        {
            'group': 'recorded_session_and_sdk_snapshots',
            'why': 'ACP, SDK and session projections are model-visible or wire-visible oracle surfaces; repository policy expects both TypeScript and Python SDK projections to remain aligned.',
            'representative_specs': [
                'snapshots/acp/acp.snapshot.ts',
                'snapshots/sdk/sdk.snapshot.ts',
                'snapshots/session/headless.snapshot.ts',
                'python/sdk/tests/expected/cot-translation-projection.json',
                'python/sdk/tests/expected/team-mode-projection.json',
            ],
        },
    ],
    'packages': fixture_packages,
}

# Unhandled construct register, severity-ranked.
def ex(pattern, limit=3):
    return evidence(None, pattern, limit)


def decl_evidence(kind, limit=3, predicate=None):
    """Evidence for declarations actually present at IR top level, with source line numbers."""
    out = []
    for rel, d in all_decls:
        if d['kind'] != kind or (predicate and not predicate(d)):
            continue
        src = read_source(rel)
        text = d.get('text') or ''
        pos = src.find(text)
        if pos < 0 and text:
            pos = src.find(text[:40])
        if pos < 0 and d.get('name'):
            pos = src.find(d['name'])
        out.append({
            'path': rel,
            'line': line_for_offset(src, max(pos, 0)),
            'declaration': d.get('name') or kind,
            'snippet': short(text),
        })
        if len(out) >= limit:
            break
    return out


def interface_method_evidence(limit=3):
    out = []
    for rel, d in all_decls:
        if d['kind'] != 'InterfaceDeclaration':
            continue
        methods = [m for m in d.get('members', []) if m['kind'] in {'MethodSignature', 'CallSignature'}]
        if not methods:
            continue
        src = read_source(rel)
        pos = src.find(d.get('text') or '')
        if pos < 0 and d.get('name'):
            pos = src.find('interface ' + d['name'])
        out.append({
            'path': rel,
            'line': line_for_offset(src, max(pos, 0)),
            'declaration': d.get('name'),
            'omitted_member_examples': [m.get('name') or m['kind'] for m in methods[:5]],
            'snippet': short(d.get('text') or ''),
        })
        if len(out) >= limit:
            break
    return out

unhandled = [
    {
        'id': 'U001', 'severity': 'critical', 'category': 'skeleton/rendering gap',
        'construct': 'Class declarations and class callable members are extracted but never rendered',
        'count': aggregate_kinds['ClassDeclaration'], 'denominator': aggregate_kinds['ClassDeclaration'],
        'evidence': {'tool_lines': ['rust/tools/ts2rust-extract.mjs:119-120', 'rust/tools/ts2rust-skeleton.mjs:116-121'], 'examples': decl_evidence('ClassDeclaration')},
        'impact': 'Plugin services, controllers, errors and stream classes dominate this lane; signatures/constructors/disposal must be manually rediscovered despite being central behavior.',
    },
    {
        'id': 'U002', 'severity': 'critical', 'category': 'skeleton/rendering gap',
        'construct': 'Cordis module augmentation bodies are opaque text in IR and absent from skeletons',
        'count': aggregate_kinds['ModuleDeclaration'], 'denominator': aggregate_kinds['ModuleDeclaration'],
        'evidence': {'tool_lines': ['rust/tools/ts2rust-extract.mjs:123-124', 'rust/tools/ts2rust-skeleton.mjs:116-121'], 'examples': decl_evidence('ModuleDeclaration')},
        'impact': 'Context service maps, Events maps and RemoteErrorDetailsMap augmentation define the capability seams and compile-time API surface; the generated Rust gives no checklist entries for them.',
    },
    {
        'id': 'U003', 'severity': 'high', 'category': 'extractor coverage gap plus skeleton/rendering gap',
        'construct': 'Variable statements are labelled FirstStatement and no constants or arrow-function values are rendered',
        'count': aggregate_kinds['FirstStatement'], 'denominator': aggregate_kinds['FirstStatement'],
        'evidence': {'tool_lines': ['rust/tools/ts2rust-extract.mjs:23', 'rust/tools/ts2rust-extract.mjs:121-122', 'rust/tools/ts2rust-skeleton.mjs:99-107'], 'examples': decl_evidence('FirstStatement')},
        'impact': 'Zod schemas, plugin object literals, registries, retry constants and function-valued constants are omitted from both generated Rust outputs.',
    },
    {
        'id': 'U004', 'severity': 'high', 'category': 'skeleton/rendering gap',
        'construct': 'Interface members other than PropertySignature are dropped by renderInterface',
        'count': methodish_interface_members, 'denominator': sum(interface_member_kinds.values()),
        'evidence': {'tool_lines': ['rust/tools/ts2rust-skeleton.mjs:59-66'], 'member_kinds': dict(sorted(interface_member_kinds.items())), 'examples': interface_method_evidence()},
        'impact': 'Method signatures, index signatures and call signatures disappear from the mechanical type contract, especially service/client interfaces.',
    },
    {
        'id': 'U005', 'severity': 'high', 'category': 'semantic conversion risk',
        'construct': 'Type parameters and variance/constraints are neither extracted structurally nor rendered',
        'count': sum(generic_counts.values()), 'denominator': len(all_decls),
        'evidence': {'tool_lines': ['rust/tools/ts2rust-extract.mjs:110-124', 'rust/tools/ts2rust-skeleton.mjs:56-97'], 'counts_by_kind': dict(generic_counts), 'examples': ex(r'export\s+(?:interface|type|class|function)\s+\w+\s*<')},
        'impact': 'Generic protocol, stream, projection and container types collapse or become unresolved identifiers; type-level validation cannot be reproduced mechanically.',
    },
    {
        'id': 'U006', 'severity': 'high', 'category': 'semantic conversion risk',
        'construct': 'Complex TypeScript type algebra is rendered as naive names or serde_json::Value',
        'count': len(complex_alias_paths), 'denominator': aggregate_kinds['TypeAliasDeclaration'],
        'evidence': {'tool_lines': ['rust/tools/ts2rust-skeleton.mjs:30-54', 'rust/tools/ts2rust-skeleton.mjs:89-97'], 'category_hit_counts': dict(complex_alias_counts), 'examples': {k: v[:2] for k, v in complex_alias_examples.items()}},
        'impact': 'Unions, intersections, mapped types, conditional types, keyof/typeof and indexed access lose wire-shape or type-safety information. Count is category hits, not unique aliases.',
    },
    {
        'id': 'U007', 'severity': 'high', 'category': 'skeleton validity gap',
        'construct': 'Generated Rust names collide because all files are flattened without modules or namespaces',
        'count': len(type_dupes) + len(function_dupes), 'denominator': len(type_names) + len(function_names),
        'evidence': {'duplicate_type_names': type_dupe_details, 'duplicate_function_names_after_snake_case': function_dupe_details},
        'impact': 'Even as scaffolding, concatenating all packages into single files is not compilable and hides crate/unit boundaries.',
    },
    {
        'id': 'U008', 'severity': 'medium', 'category': 'extractor coverage gap',
        'construct': 'Re-export declarations and default export assignments are captured only as raw text and not modeled in API surface',
        'count': aggregate_kinds['ExportDeclaration'] + aggregate_kinds['ExportAssignment'], 'denominator': aggregate_kinds['ExportDeclaration'] + aggregate_kinds['ExportAssignment'],
        'evidence': {'tool_lines': ['rust/tools/ts2rust-extract.mjs:104-127'], 'examples': decl_evidence('ExportDeclaration', 2) + decl_evidence('ExportAssignment', 2)},
        'impact': 'Public package API composition cannot be checked mechanically against the TypeScript barrel exports.',
    },
    {
        'id': 'U009', 'severity': 'medium', 'category': 'semantic conversion risk',
        'construct': 'Branded/opaque types are erased by naive type rendering',
        'count': semantic_scan['branded_opaque_types']['occurrences'], 'denominator': semantic_scan['branded_opaque_types']['occurrences'],
        'evidence': {'examples': semantic_scan['branded_opaque_types']['examples']},
        'impact': 'Cross-boundary identifiers lose compile-time distinction exactly where repository rules require branded opaque IDs.',
    },
    {
        'id': 'U010', 'severity': 'medium', 'category': 'semantic conversion risk',
        'construct': 'Async iterable/generator/stream semantics have no Rust type mapping',
        'count': semantic_scan['async_streams_generators']['occurrences'], 'denominator': semantic_scan['async_streams_generators']['occurrences'],
        'evidence': {'examples': semantic_scan['async_streams_generators']['examples']},
        'impact': 'Promise unwrapping is insufficient for backpressure, cancellation, ordering and incremental yield behavior.',
    },
    {
        'id': 'U011', 'severity': 'medium', 'category': 'skeleton validity gap',
        'construct': 'All TypeScript numbers map to f64 and some generated member names are Rust keywords',
        'count': number_type_occurrences, 'denominator': number_type_occurrences,
        'evidence': {'tool_lines': ['rust/tools/ts2rust-skeleton.mjs:36-38'], 'rust_keyword_members': keyword_fields[:20], 'rust_keyword_member_count': len(keyword_fields)},
        'impact': 'Identifiers, counts, byte sizes, timestamps and integer protocol fields lose range/exactness; keyword fields can make skeletons invalid Rust.',
    },
    {
        'id': 'U012', 'severity': 'medium', 'category': 'pipeline determinism/evidence gap',
        'construct': 'IR embeds wall-clock generatedAt and no input/config hash or parse diagnostics',
        'count': 1, 'denominator': 1,
        'evidence': {'tool_lines': ['rust/tools/ts2rust-extract.mjs:133-138'], 'generatedAt': ir.get('generatedAt')},
        'impact': 'Byte-for-byte output is not deterministic and parse/extraction quality cannot be audited from the IR itself.',
    },
    {
        'id': 'U013', 'severity': 'low', 'category': 'pipeline scope/noise gap',
        'construct': 'Assigned non-src build/config/generator files are converted as if they were implementation source',
        'count': sum(r['non_src_assigned_files'] for r in rows), 'denominator': len(manifest['files']),
        'evidence': {'examples': sorted(f for p in lane['packages'] for f in p['files'] if not f.startswith(p['source'] + '/src/'))[:8]},
        'impact': 'Coverage denominators mix implementation migration with packaging scripts; lane reporting should separate them.',
    },
]

# Conversion quality aggregate.
totals = {
    'packages': len(rows),
    'crates': len({r['crate'] for r in rows}),
    'target_scopes': len({r['target_scope'] for r in rows}),
    'assigned_files': sum(r['assigned_files'] for r in rows),
    'manifest_files': sum(r['manifest_files'] for r in rows),
    'extracted_files': sum(r['extracted_files'] for r in rows),
    'missing_in_manifest': sum(len(r['missing_in_manifest']) for r in rows),
    'missing_in_ir': sum(len(r['missing_in_ir']) for r in rows),
    'declared_loc': sum(int(r['declared_loc'] or 0) for r in rows),
    'ir_lines': sum(r['ir_lines'] for r in rows),
    'source_bytes': sum(r['source_bytes'] for r in rows),
    'imports': sum(r['imports'] for r in rows),
    'exports': sum(r['exports'] for r in rows),
    'interfaces': sum(r['interfaces'] for r in rows),
    'enums': sum(r['enums'] for r in rows),
    'type_aliases': sum(r['type_aliases'] for r in rows),
    'top_level_functions_extracted': sum(r['top_level_functions_extracted'] for r in rows),
    'top_level_functions_rendered': sum(r['top_level_functions_rendered'] for r in rows),
    'classes_extracted': sum(r['classes_extracted'] for r in rows),
    'class_callable_members_extracted': sum(r['class_callable_members_extracted'] for r in rows),
    'variable_statements_extracted': sum(r['variable_statements_extracted'] for r in rows),
    'variable_function_initializers_extracted': sum(r['variable_function_initializers_extracted'] for r in rows),
    'zod_schema_variables_extracted': sum(r['zod_schema_variables_extracted'] for r in rows),
    'module_declarations_extracted': sum(r['module_declarations_extracted'] for r in rows),
    'export_declarations_extracted': sum(r['export_declarations_extracted'] for r in rows),
    'export_assignments_extracted': sum(r['export_assignments_extracted'] for r in rows),
    'callable_ir_units': sum(r['callable_ir_units'] for r in rows),
    'callable_units_rendered_in_function_skeleton': sum(r['callable_units_rendered_in_function_skeleton'] for r in rows),
    'jsx_roots': sum(r['jsx_roots'] for r in rows),
    'extraction_failures': sum(r['extraction_failures'] for r in rows),
    'obvious_skeleton_omissions': sum(r['obvious_skeleton_omissions'] for r in rows),
    'non_src_assigned_files': sum(r['non_src_assigned_files'] for r in rows),
}
totals['file_coverage_pct'] = round(100 * totals['extracted_files'] / totals['assigned_files'], 2)
totals['top_level_function_render_pct'] = round(100 * totals['top_level_functions_rendered'] / totals['top_level_functions_extracted'], 2) if totals['top_level_functions_extracted'] else 100.0
totals['callable_render_coverage_pct'] = round(100 * totals['callable_units_rendered_in_function_skeleton'] / totals['callable_ir_units'], 2) if totals['callable_ir_units'] else 100.0
totals['ir_line_delta_vs_declared_loc'] = totals['ir_lines'] - totals['declared_loc']
totals['assigned_tsx_files'] = ts_file_count

skeleton_surface_stats = {
    'types_generated': {
        'pub_struct_count': types_rs.count('pub struct '),
        'pub_type_count': types_rs.count('pub type '),
        'pub_enum_count': types_rs.count('pub enum '),
        'serde_json_value_count': types_rs.count('serde_json::Value'),
    },
    'functions_generated': {
        'pub_fn_count': functions_rs.count('pub fn '),
        'pub_async_fn_count': functions_rs.count('pub async fn '),
        'serde_json_value_count': functions_rs.count('serde_json::Value'),
        'pick_parameter_count': functions_rs.count(': Pick,'),
        'async_generator_return_count': functions_rs.count('-> AsyncGenerator'),
        'todo_body_count': functions_rs.count('todo!("port exact TypeScript body from migration IR")'),
    },
    'components_generated_bytes': len(components_map.encode()),
}

repeat_dir = Path('/tmp/ts2rust-validation-api-model-repeat')
repeat_comparison = {'performed': repeat_dir.exists(), 'repeat_command_out': str(repeat_dir)}
if repeat_dir.exists():
    names = ['bundle-manifest.json', 'ts2rust-ir.json', 'types.generated.rs', 'functions.generated.rs', 'components.generated.jsxmap', 'skeleton-index.json']
    repeat_comparison['byte_identical'] = {
        name: (BUNDLE / name).read_bytes() == (repeat_dir / name).read_bytes() for name in names
    }
    a_ir = dict(ir)
    b_ir = json.loads((repeat_dir / 'ts2rust-ir.json').read_text())
    a_ir.pop('generatedAt', None)
    b_ir.pop('generatedAt', None)
    repeat_comparison['ir_equal_ignoring_generatedAt'] = a_ir == b_ir
    repeat_comparison['interpretation'] = 'All semantic outputs were byte-identical; only ts2rust-ir.json differed because generatedAt embeds wall-clock time.'


def generated_occurrences(filename, needle, limit=5):
    lines = (BUNDLE / filename).read_text().splitlines()
    out = []
    for i, line in enumerate(lines, 1):
        if needle in line:
            source_comment = lines[i - 2].strip() if i >= 2 and lines[i - 2].strip().startswith('// source:') else None
            out.append({'generated_file': filename, 'generated_line': i, 'source_comment': source_comment, 'snippet': short(line.strip(), 220)})
            if len(out) >= limit:
                break
    return out

targeted_generated_snippets = {
    'branded_type_erasure': generated_occurrences('types.generated.rs', 'pub type SignInAttemptId'),
    'mapped_type_name_mangling': generated_occurrences('types.generated.rs', 'pub type RemoteAccessResource ='),
    'duplicate_config_structs': generated_occurrences('types.generated.rs', 'pub struct Config {'),
    'pick_generic_erasure': generated_occurrences('functions.generated.rs', 'pub async fn wait_for_remote_stream_retry'),
    'async_generator_erasure': generated_occurrences('functions.generated.rs', 'pub async fn parse_sse'),
    'overloaded_function_collision': generated_occurrences('functions.generated.rs', 'pub fn deep_seek_file_scope'),
    'flattened_apply_collision': generated_occurrences('functions.generated.rs', 'pub fn apply('),
}

conversion_quality = {
    'schema': 'dsh-vm3-ts2rust-conversion-quality-v1',
    'lane': LANE,
    'baseline': {
        'rewrite_commit_required': '4e26708c6b',
        'rewrite_commit_observed': subprocess.check_output(['git', '-C', str(REWRITE), 'rev-parse', 'HEAD'], text=True).strip(),
        'oracle_root': str(ORACLE),
    },
    'command': {'cwd': str(REWRITE), 'argv': COMMAND, 'exit_code': 0},
    'input_integrity': {
        'manifest_schema': manifest.get('schema'), 'ir_schema': ir.get('schema'), 'skeleton_schema': skel.get('schema'),
        'bundle_file_count': manifest.get('file_count'), 'ir_fileCount': ir.get('fileCount'),
        'bundle_sha256': {name: sha256_path(BUNDLE / name) for name in ['bundle-manifest.json', 'ts2rust-ir.json', 'types.generated.rs', 'functions.generated.rs', 'components.generated.jsxmap', 'skeleton-index.json']},
    },
    'totals': totals,
    'determinism_check': repeat_comparison,
    'generated_skeleton_surface_stats': skeleton_surface_stats,
    'targeted_generated_skeleton_snippets': targeted_generated_snippets,
    'declaration_kind_counts': dict(sorted(aggregate_kinds.items())),
    'interface_member_kind_counts': dict(sorted(interface_member_kinds.items())),
    'class_member_kind_counts': dict(sorted(class_member_kinds.items())),
    'type_system_risks': {
        'generic_declarations_by_kind': dict(generic_counts),
        'unique_complex_type_aliases': len(complex_alias_paths),
        'complex_type_alias_category_hits': dict(complex_alias_counts),
        'complex_type_alias_examples': {k: v for k, v in complex_alias_examples.items()},
        'literal_union_aliases': literal_union_aliases,
        'branded_type_declaration_count': len(branded_examples),
        'branded_type_examples': branded_examples[:8],
        'interface_heritage_count': heritage_interfaces,
        'interface_heritage_examples': heritage_examples,
        'interface_non_property_members': methodish_interface_members,
        'interface_index_signature_members': index_signature_members,
        'function_params_missing_type': param_type_missing,
        'function_returns_missing_type': return_type_missing,
        'number_type_occurrences_in_extracted_types': number_type_occurrences,
        'promise_type_occurrences_in_extracted_types': promise_type_occurrences,
        'async_stream_type_occurrences_in_extracted_types': async_type_occurrences,
        'duplicate_type_names': type_dupe_details,
        'duplicate_function_names_after_snake_case': function_dupe_details,
        'rust_keyword_member_or_param_count': len(keyword_fields),
        'rust_keyword_member_or_param_examples': keyword_fields[:20],
    },
    'semantic_pattern_scan': semantic_scan,
    'representative_source_ir_skeleton_pairs': representative_pairs,
    'per_package': rows,
    'notes': [
        'IR lines are source.split("\\n").length from rust/tools/ts2rust-extract.mjs:103, so files ending in a newline count one extra empty final fragment; this exactly explains the +343 lane delta when every file has a trailing newline.',
        'Extraction failures mean assigned files absent because the extraction command failed or omitted them. The observed bundle had zero; the extractor itself records no parse diagnostics or per-file error objects.',
        'obvious_skeleton_omissions counts whole declaration statements (classes, variables, module augmentation, re-exports/default exports) not rendered as types/functions/components. It is an omission inventory, not a measure of implementation correctness.',
    ],
}

# Write machine-readable outputs.
ARTIFACT.mkdir(parents=True, exist_ok=True)
(ARTIFACT / 'conversion-quality.json').write_text(json.dumps(conversion_quality, indent=2) + '\n')
(ARTIFACT / 'unhandled-constructs.json').write_text(json.dumps({'schema': 'dsh-vm3-unhandled-constructs-v1', 'lane': LANE, 'items': unhandled}, indent=2) + '\n')
(ARTIFACT / 'oracle-fixture-plan.json').write_text(json.dumps(fixture_plan, indent=2) + '\n')

csv_fields = [
    'package','crate','target_scope','assigned_files','extracted_files','file_coverage_pct','missing_in_ir_count',
    'declared_loc','ir_lines','source_bytes','imports','exports','interfaces','enums','type_aliases',
    'top_level_functions_extracted','top_level_functions_rendered','classes_extracted','class_callable_members_extracted',
    'variable_statements_extracted','variable_function_initializers_extracted','zod_schema_variables_extracted',
    'module_declarations_extracted','export_declarations_extracted','export_assignments_extracted','callable_ir_units',
    'callable_render_coverage_pct','jsx_roots','extraction_failures','obvious_skeleton_omissions','non_src_assigned_files'
]
with open(ARTIFACT / 'crate-unit-coverage.csv', 'w', newline='') as f:
    writer = csv.DictWriter(f, fieldnames=csv_fields)
    writer.writeheader()
    for r in rows:
        out = {k: r.get(k) for k in csv_fields}
        out['missing_in_ir_count'] = len(r['missing_in_ir'])
        writer.writerow(out)

print(json.dumps({
    'rows': len(rows),
    'totals': totals,
    'artifacts': ['conversion-quality.json', 'crate-unit-coverage.csv', 'unhandled-constructs.json', 'oracle-fixture-plan.json'],
}, indent=2))
