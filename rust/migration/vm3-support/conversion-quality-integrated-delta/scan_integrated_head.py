#!/usr/bin/env python3
"""Read-only integrated-head static scanner for migration target scopes."""
import json
import os
import re
from pathlib import Path

ROOT = Path('/Users/devin/repos/deepseek-harness-gpui')
OUT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/conversion-quality-integrated-delta')

manifest = json.load(open(ROOT / 'rust/migration/manifest.json'))
lanes = json.load(open(ROOT / 'rust/migration/lanes.json'))['lanes']
support = json.load(open(ROOT / 'rust/migration/shared-support-assignments.json'))

original_by_source = {}
crate_by_source = {}
for lane in lanes:
    for pkg in lane['packages']:
        original_by_source[pkg['source']] = lane['lane']
        crate_by_source[pkg['source']] = pkg['crate']
support_by_source = {}
for lane_name, lane in support.items():
    for pkg in lane.get('packages', []):
        support_by_source.setdefault(pkg['source'], []).append(lane_name)

placeholder_re = re.compile(r'Replace this placeholder with the Rust implementation owned by this unit')
mod_re = re.compile(r'^\s*(?:pub\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;', re.M)
item_re = re.compile(r'^\s*(?:pub\s+)?(?:async\s+)?(?:fn|struct|enum|trait|impl|const|static|type|mod)\b', re.M)
test_re = re.compile(r'#\[cfg\(test\)\]|#\[test\]|#\[tokio::test\]')
todo_macro_re = re.compile(r'\b(?:todo|unimplemented)!\s*\(')

rows = []
for unit in manifest['units']:
    for pkg in unit['packages']:
        scope = pkg['target_scope']
        path = ROOT / scope
        files = sorted(path.rglob('*.rs')) if path.is_dir() else []
        text_parts = []
        total_lines = 0
        total_bytes = 0
        unresolved = []
        for file in files:
            text = file.read_text(errors='ignore')
            text_parts.append(text)
            total_lines += text.count('\n') + (1 if text else 0)
            total_bytes += len(text.encode())
            if file.name == 'mod.rs':
                # Only top-level `mod name;` declarations require sibling files. Nested
                # inline modules (for example `pub mod generated { pub mod icons; }`)
                # resolve beneath that inline module directory, while `#[path = ...]`
                # overrides the sibling rule entirely.
                depth = 0
                inline_depths = []
                path_override = False
                for line in text.splitlines():
                    stripped = line.strip()
                    top_level = depth == 0 and not inline_depths
                    direct = re.match(r'^(?:pub\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;', stripped)
                    inline = re.match(r'^(?:pub\s+)?mod\s+[A-Za-z_][A-Za-z0-9_]*\s*\{', stripped)
                    if direct and top_level and not path_override:
                        mod = direct.group(1)
                        if not ((file.parent / f'{mod}.rs').exists() or (file.parent / mod / 'mod.rs').exists()):
                            unresolved.append(f'{file.relative_to(ROOT)}::{mod}')
                    if inline and not inline_depths:
                        inline_depths.append(depth + 1)
                    opens = line.count('{')
                    closes = line.count('}')
                    depth += opens - closes
                    inline_depths = [d for d in inline_depths if depth >= d]
                    path_override = '#[path' in stripped or (path_override and not direct)
                    if direct:
                        path_override = False
        text = '\n'.join(text_parts)
        code_lines = [line for line in text.splitlines() if line.strip() and not line.strip().startswith('//')]
        exact_marker = bool(placeholder_re.search(text))
        item_count = len(item_re.findall(text))
        test_count = len(test_re.findall(text))
        todo_macro_count = len(todo_macro_re.findall(text))
        if not path.is_dir():
            status = 'missing-directory'
        elif not files:
            status = 'no-rust-files'
        elif exact_marker and item_count == 0:
            status = 'placeholder-only'
        elif len(code_lines) <= 8 and item_count <= 2:
            status = 'small-surface-review-required'
        elif exact_marker:
            status = 'substantive-with-stale-placeholder-marker'
        else:
            status = 'substantive-static-unverified'
        rows.append({
            'target_scope': scope,
            'unit_id': unit['id'],
            'source_package': pkg['source'],
            'crate': pkg['crate'],
            'original_lane': original_by_source.get(pkg['source'], 'unmapped'),
            'support_lanes': support_by_source.get(pkg['source'], []),
            'oracle_loc': pkg['loc'],
            'oracle_file_count': len(pkg.get('files', [])),
            'oracle_files': [f['path'] if isinstance(f, dict) else f for f in pkg.get('files', [])],
            'rust_file_count': len(files),
            'rust_lines': total_lines,
            'rust_bytes': total_bytes,
            'rust_item_count': item_count,
            'rust_test_marker_count': test_count,
            'todo_or_unimplemented_macro_count': todo_macro_count,
            'exact_placeholder_marker': exact_marker,
            'unresolved_local_module_refs': unresolved,
            'implementation_status': status,
        })

counts = {}
for row in rows:
    counts[row['implementation_status']] = counts.get(row['implementation_status'], 0) + 1
missing_module_scopes = [r for r in rows if r['unresolved_local_module_refs']]
by_original_lane = {}
for row in rows:
    lane = row['original_lane']
    bucket = by_original_lane.setdefault(lane, {'target_scope_rows': 0, 'status_counts': {}, 'oracle_loc': 0, 'rust_lines': 0})
    bucket['target_scope_rows'] += 1
    bucket['oracle_loc'] += row['oracle_loc']
    bucket['rust_lines'] += row['rust_lines']
    bucket['status_counts'][row['implementation_status']] = bucket['status_counts'].get(row['implementation_status'], 0) + 1

scan = {
    'schema': 'dsh-vm3-integrated-head-static-scan-v1',
    'integrated_baseline': '57a22bc1c9747bb065bf72aa8a7435697f503641',
    'method': 'read-only static scan; no compilation, execution, git mutation, oracle edit, or production edit',
    'manifest_implementation_units': manifest['implementation_units'],
    'manifest_target_scope_rows': len(rows),
    'broad_lane_package_entries': sum(len(x['packages']) for x in lanes),
    'support_lane_count': len(support),
    'status_counts': counts,
    'placeholder_or_missing_count': sum(counts.get(k, 0) for k in ['missing-directory', 'no-rust-files', 'placeholder-only']),
    'small_surface_review_count': counts.get('small-surface-review-required', 0),
    'substantive_static_unverified_count': counts.get('substantive-static-unverified', 0) + counts.get('substantive-with-stale-placeholder-marker', 0),
    'unresolved_local_module_scope_count': len(missing_module_scopes),
    'unresolved_local_module_ref_count': sum(len(r['unresolved_local_module_refs']) for r in missing_module_scopes),
    'by_original_lane': by_original_lane,
    'rows': rows,
}
OUT.joinpath('integrated-head-static-scan.json').write_text(json.dumps(scan, indent=2) + '\n')
print(json.dumps({k: scan[k] for k in ['manifest_target_scope_rows','status_counts','placeholder_or_missing_count','small_surface_review_count','substantive_static_unverified_count','unresolved_local_module_scope_count','unresolved_local_module_ref_count']}, indent=2))
