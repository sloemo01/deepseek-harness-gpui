#!/usr/bin/env python3
"""Lightweight static scan for duplicate Rust module names in one lexical scope."""
from pathlib import Path
import collections
import json
import re
import sys

root = Path(sys.argv[1]) if len(sys.argv) > 1 else Path('rust')

def strip_rs(source: str) -> str:
    out = []
    i = 0
    state = 'code'
    block_depth = 0
    raw_hashes = 0
    while i < len(source):
        c = source[i]
        nxt = source[i + 1] if i + 1 < len(source) else ''
        if state == 'code':
            if c == '/' and nxt == '/':
                state = 'line'; out.extend('  '); i += 2; continue
            if c == '/' and nxt == '*':
                state = 'block'; block_depth = 1; out.extend('  '); i += 2; continue
            if c == 'r':
                j = i + 1
                while j < len(source) and source[j] == '#':
                    j += 1
                if j < len(source) and source[j] == '"':
                    raw_hashes = j - i - 1
                    state = 'raw'
                    out.extend(' ' * (j - i + 1))
                    i = j + 1
                    continue
            if c == '"':
                state = 'str'; out.append(' '); i += 1; continue
            if c == "'" and i + 2 < len(source) and source[i + 2] == "'":
                out.extend('   '); i += 3; continue
            out.append(c); i += 1; continue
        if state == 'line':
            out.append('\n' if c == '\n' else ' ')
            if c == '\n': state = 'code'
            i += 1; continue
        if state == 'block':
            if c == '/' and nxt == '*':
                block_depth += 1; out.extend('  '); i += 2; continue
            if c == '*' and nxt == '/':
                block_depth -= 1; out.extend('  '); i += 2
                if block_depth == 0: state = 'code'
                continue
            out.append('\n' if c == '\n' else ' '); i += 1; continue
        if state == 'str':
            if c == '\\' and i + 1 < len(source):
                out.extend('  '); i += 2; continue
            if c == '"': state = 'code'
            out.append('\n' if c == '\n' else ' '); i += 1; continue
        if state == 'raw':
            if c == '"' and source[i + 1:i + 1 + raw_hashes] == '#' * raw_hashes:
                out.extend(' ' * (1 + raw_hashes)); i += 1 + raw_hashes; state = 'code'; continue
            out.append('\n' if c == '\n' else ' '); i += 1; continue
    return ''.join(out)

token_re = re.compile(r'\bmod\s+([A-Za-z_][A-Za-z0-9_]*)\s*([{;])|[{}]')
findings = []
for file in sorted(root.rglob('*.rs')):
    if 'target' in file.parts or 'migration' in file.parts:
        continue
    source = file.read_text(errors='ignore')
    clean = strip_rs(source)
    root_scope = {'name': '<root>', 'open_depth': 0, 'children': []}
    stack = [root_scope]
    depth = 0
    for match in token_re.finditer(clean):
        token = match.group(0)
        if token == '{':
            depth += 1
            continue
        if token == '}':
            depth -= 1
            while len(stack) > 1 and stack[-1]['open_depth'] > depth:
                stack.pop()
            continue
        while len(stack) > 1 and stack[-1]['open_depth'] > depth:
            stack.pop()
        name, terminator = match.group(1), match.group(2)
        line = source.count('\n', 0, match.start()) + 1
        child = {'name': name, 'line': line, 'kind': 'inline' if terminator == '{' else 'external', 'open_depth': depth + 1, 'children': []}
        stack[-1]['children'].append(child)
        if terminator == '{':
            depth += 1
            stack.append(child)

    def walk(scope, path):
        grouped = collections.defaultdict(list)
        for child in scope['children']:
            grouped[child['name']].append(child)
        for name, children in grouped.items():
            if len(children) > 1:
                findings.append({
                    'file': str(file),
                    'scope': path,
                    'module': name,
                    'lines': [child['line'] for child in children],
                    'kinds': [child['kind'] for child in children],
                })
        for child in scope['children']:
            if child['kind'] == 'inline':
                walk(child, f'{path}::{name}' if False else (path + '::' + child['name'] if path != '<root>' else child['name']))
    walk(root_scope, '<root>')

ambiguity = []
for directory in root.rglob('*'):
    if not directory.is_dir() or 'target' in directory.parts or 'migration' in directory.parts:
        continue
    for file in directory.glob('*.rs'):
        conflict = directory / file.stem / 'mod.rs'
        if file.stem != 'mod' and conflict.exists():
            ambiguity.append({'file': str(file), 'conflict': str(conflict)})

workspace_duplicates = {}
manifest = root / 'Cargo.toml'
if manifest.exists():
    text = manifest.read_text()
    member_match = re.search(r'members\s*=\s*\[(.*?)\]\s*\n\s*\[workspace\.package\]', text, re.S)
    if member_match:
        members = re.findall(r'"([^"]+)"', member_match.group(1))
        workspace_duplicates = {k: v for k, v in collections.Counter(members).items() if v > 1}

print(json.dumps({
    'root': str(root.resolve()),
    'same_scope_module_duplicates': findings,
    'file_directory_module_ambiguity': ambiguity,
    'workspace_member_duplicates': workspace_duplicates,
}, indent=2, sort_keys=True))
