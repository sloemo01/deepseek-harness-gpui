#!/usr/bin/env python3
"""Validate the ui-file-dnd attachment extraction artifacts.

This is a self-contained artifact checker, not a product test. It assumes the
TypeScript oracle remains at /Users/devin/repos/deepseek-harness.
"""
from pathlib import Path
import csv
import json
import re
import sys

ROOT = Path(__file__).resolve().parent
ORACLE = Path('/Users/devin/repos/deepseek-harness')
errors: list[str] = []

def fail(msg: str) -> None:
    errors.append(msg)

contract_path = ROOT / 'attachment-file-contract.json'
csv_path = ROOT / 'file-type-map.csv'
if not contract_path.exists():
    fail('missing attachment-file-contract.json')
    sys.exit(1)
contract = json.loads(contract_path.read_text())
if contract.get('schema') != 'dsh-vm3.ui-file-dnd-attachment-contract.v1':
    fail('unexpected schema')
reqs = contract.get('requirements')
if not isinstance(reqs, list) or len(reqs) < 40:
    fail('expected at least 40 requirements')
else:
    ids = [r.get('id') for r in reqs]
    if len(ids) != len(set(ids)):
        fail('duplicate requirement ids')
    required_areas = {
        'file picker', 'paste', 'drag and drop', 'validation', 'path references',
        'attachments', 'upload states', 'upload wire', 'send interaction',
        'attachment rail', 'attachment preview', 'outgoing drag', 'file actions',
        'type/icon mapping', 'workspace files', 'directory picker', 'error behavior'
    }
    areas = {r.get('area') for r in reqs}
    missing = required_areas - areas
    if missing:
        fail('missing required areas: ' + ', '.join(sorted(missing)))
    for r in reqs:
        rid = r.get('id', '<unknown>')
        for key in ('contract', 'evidence', 'parity_priority'):
            if key not in r:
                fail(f'{rid}: missing {key}')
        if not r.get('evidence'):
            fail(f'{rid}: no evidence')
        for ev in r.get('evidence', []):
            p = Path(ev.get('path', ''))
            if not p.exists():
                fail(f'{rid}: evidence path missing: {p}')
                continue
            lines = ev.get('lines', '')
            if not isinstance(lines, str) or not re.fullmatch(r'(?:\d+-\d+|\d+)(,(?:\d+-\d+|\d+))*', lines):
                fail(f'{rid}: malformed line citation {lines!r}')
                continue
            count = sum(1 for _ in p.open(errors='replace'))
            for part in lines.split(','):
                if '-' in part:
                    a, b = map(int, part.split('-'))
                else:
                    a = b = int(part)
                if a < 1 or b < a or b > count:
                    fail(f'{rid}: citation {part} outside {p} line count {count}')

if not csv_path.exists():
    fail('missing file-type-map.csv')
else:
    rows = list(csv.DictReader(csv_path.open()))
    if len(rows) < 250:
        fail('expected at least 250 type-map rows')
    seen = set()
    for row in rows:
        key = (row['mapping_scope'], row['key'])
        if key in seen:
            fail(f'duplicate type map row {key}')
        seen.add(key)
    for expected in [('code_extension','rs','rust'), ('traditional_extension','pdf','pdf'), ('fallback','*','other')]:
        if not any((row['mapping_scope'], row['key'], row['file_type']) == expected for row in rows):
            fail(f'missing expected type-map row {expected}')

if errors:
    for msg in errors:
        print('ERROR:', msg, file=sys.stderr)
    sys.exit(1)
print(f'ok: {len(reqs)} requirements, {len(rows) if csv_path.exists() else 0} type-map rows')
