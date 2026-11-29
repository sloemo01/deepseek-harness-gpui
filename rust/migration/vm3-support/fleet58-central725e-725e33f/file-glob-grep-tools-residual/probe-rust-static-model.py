#!/usr/bin/env python3
"""Faithful small-scale transcription of rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs
at 725e33f29b3c3e336fa9aade145c7de68d95701b; target u110a blob 071b0beaf00a7d29a86fc021cf8fe7856546860f is byte-identical to fleet57 candidate 4265dcaee0524760e053106a80a1dab890e3831f. Used only to expose algorithmic parity deltas
without running cargo (fleet constraint)."""
import json

def rust_char_allowed(ch):
    # Rust char::is_alphanumeric plus '_'/' '/'.'/'-' (Unicode alphanumeric, unlike JS \w).
    return ch.isalnum() or ch in '_ .-'

def build_glob_command(pattern, path=None):
    parts_split = pattern.split('/')
    directories = parts_split[:max(len(parts_split)-1, 0)]
    pruning = []
    excludes = ['.git', '.svn', '.hg', '.bzr', '.jj', '.sl']
    if path is None and directories and all(part and all(rust_char_allowed(c) for c in part) and part not in ('.', '..') and part not in excludes for part in directories):
        unique = []
        for part in directories:
            if part not in unique: unique.append(part)
        directory_glob = '--glob={' + ','.join(unique) + '}/'
        if len(directory_glob) + len('--glob=!**') + 2 <= 8 * 1024:
            pruning += ['--glob=!**', directory_glob]
    parts = ['--files'] + pruning + ['--glob=' + pattern, '--sort=modified', '--no-ignore', '--hidden']
    for name in excludes:
        parts += ['--glob=!**/' + name, '--glob=!**/' + name + '/**']
    if path is not None: parts += ['--', path]
    return parts

def sample_across_top_level(paths, max_items, root='.'):
    # Transcribed for the probe cases: relative paths with '/' separator and root '.'.
    groups = {}
    order = []
    for path in paths:
        rel = path[2:] if root == '.' and path.startswith('./') else path
        key = rel.lstrip('/').split('/')[0]
        if key not in groups:
            order.append(key); groups[key] = []
        groups[key].append(path)
    indices = {}
    taken = []
    while len(taken) < max_items:
        progressed = False
        for key in order:
            if len(taken) >= max_items: break
            index = indices.get(key, 0)
            if index < len(groups[key]):
                taken.append((key, groups[key][index]))
                indices[key] = index + 1
                progressed = True
        if not progressed: break
    return {'items': [p for _, p in taken], 'shown': len(set(k for k, _ in taken)), 'total': len(groups)}

def parse_record_scalar():
    # serde_json Value::get("type") on scalar JSON is None, so Rust returns Ok(None)
    # before any object validation; unlike the oracle, the scalar is skipped.
    return {'ok': True, 'value': []}

def parse_line_number(number):
    # serde_json::Value::as_u64 accepts only nonnegative integer JSON numbers.
    return {'ok': True, 'value': number} if isinstance(number, int) and number >= 0 else {'ok': False, 'error': 'grep received malformed ripgrep --json output (a match record has no line number)'}

out = {
  'sample_skewed_rust_static_model': sample_across_top_level(['a/1','a/2','a/3','b/1'], 3, '.'),
  'glob_unicode_command_rust_static_model': build_glob_command('é/*.ts'),
  'grep_scalar_record_rust_static_model': parse_record_scalar(),
  'grep_fractional_line_rust_static_model': parse_line_number(1.5),
  'grep_negative_line_rust_static_model': parse_line_number(-2),
}
print(json.dumps(out, indent=2, ensure_ascii=False))
