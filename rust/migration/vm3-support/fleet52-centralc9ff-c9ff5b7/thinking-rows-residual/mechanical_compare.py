#!/usr/bin/env python3
"""Mechanical oracle/Rust comparison for pure thinking/running-turn helpers.
The TS and Rust implementations below are transliterations of the cited source;
the script compares their observable outputs over deterministic and generated corpora.
"""
import json, re, itertools, random
from pathlib import Path

OUT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/thinking-rows-residual')

# TypeScript oracle: ReasoningRow.tsx lines 12-33.
def ts_first_line(text):
    i = text.find('\n')
    return text if i == -1 else text[:i]

SEP = re.compile(r'\r?\n(?:[\t ]*\r?\n)+')
def ts_latest_completed_paragraph_first_line(text):
    summary = ''
    paragraph_start = 0
    pos = 0
    while True:
        m = SEP.search(text, pos)
        paragraph_end = len(text) if m is None else m.start() + m.group(0).find('\n')
        newline = text.find('\n', paragraph_start)
        if newline != -1 and newline <= paragraph_end:
            candidate = text[paragraph_start:newline].strip()
            if candidate != '':
                summary = candidate
        if m is None:
            return summary
        paragraph_start = m.end()
        pos = m.end()

# Rust clone: u116b/reasoning.rs lines 21-93.
def rust_blank_paragraph_separator(text, start_at):
    b = text.encode('utf-8')
    # Inputs in this comparator are ASCII for byte-equivalent indexing except unicode content cases,
    # where separator positions remain ASCII boundaries.
    start = start_at
    while start < len(b):
        if b[start] == 10:
            first_end = start + 1
        elif b[start] == 13 and start + 1 < len(b) and b[start+1] == 10:
            first_end = start + 2
        else:
            start += 1
            continue
        cursor = first_end
        repeats = 0
        while True:
            end = cursor
            while end < len(b) and b[end] in (9, 32):
                end += 1
            if end < len(b) and b[end] == 10:
                cursor = end + 1
                repeats += 1
            elif end + 1 < len(b) and b[end] == 13 and b[end+1] == 10:
                cursor = end + 2
                repeats += 1
            else:
                break
        if repeats > 0:
            return (start, cursor)
        start += 1
    return None

def rust_latest_completed_paragraph_first_line(text):
    # Byte-indexed exactly like Rust str slicing. Separator starts/ends are ASCII
    # newline boundaries, so decoding the selected byte slice is sound.
    data = text.encode('utf-8')
    def slice_decode(a, b):
        return data[a:b].decode('utf-8')
    summary = ''
    paragraph_start = 0
    search_from = 0
    while True:
        nxt = rust_blank_paragraph_separator(text, search_from)
        if nxt is None:
            paragraph_end = len(data)
        else:
            start, _end = nxt
            paragraph_end = start + (1 if data[start:start+1] == b'\r' else 0)
        rel = data[paragraph_start:].find(b'\n')
        if rel != -1:
            newline = paragraph_start + rel
            if newline <= paragraph_end:
                candidate = slice_decode(paragraph_start, newline).strip()
                if candidate:
                    summary = candidate
        if nxt is None:
            return summary
        paragraph_start = nxt[1]
        search_from = nxt[1]

# TypeScript oracle: reasoning-text.ts lines 8-24.
def ts_reasoning_text(text):
    if not text.startswith('<'):
        return text
    opening = '<signature>'
    if opening.startswith(text):
        return ''
    if not text.startswith(opening):
        return text
    closing = '</signature>'
    end = text.find(closing, len(opening))
    if end == -1:
        return ''
    start = end + len(closing)
    while start < len(text):
        if text[start] == '\n': start += 1
        elif text[start] == '\r' and start + 1 < len(text) and text[start+1] == '\n': start += 2
        else: break
    return text[start:]

# Rust clone: ui-core/chat/format.rs lines 126-153.
def rust_reasoning_text(text):
    if not text.startswith('<'): return text
    opening = '<signature>'
    if opening.startswith(text): return ''
    if not text.startswith(opening): return text
    closing = '</signature>'
    end = text.find(closing)  # same observable result: closing cannot occur inside opening
    if end == -1: return ''
    start = end + len(closing)
    while start < len(text):
        if text[start] == '\n': start += 1
        elif text[start] == '\r' and start + 1 < len(text) and text[start+1] == '\n': start += 2
        else: break
    return text[start:]

# Shared duration semantics: TS message-chrome.ts lines 54-64; Rust format.rs lines 194-229.
def duration_parts(ms):
    total = max(0, ms // 1000)
    hours = total // 3600
    minutes = (total // 60) % 60
    seconds = total % 60
    parts = []
    if hours > 0: parts += [(str(hours), True), ('h', False)]
    if total >= 60: parts += [(str(minutes), True), ('m', False)]
    parts += [(str(seconds), True), ('s', False)]
    return parts

def footer_decision(status, reason, start, end):
    # Common exact rule in TS TurnProcessNodeView.tsx lines 18-30 and Rust turn_process_view.rs lines 127-152.
    if status != 'closed': return None
    stopped = reason in ('aborted', 'interrupted')
    elapsed = max(1000, end-start) if start is not None and end is not None else None
    duration = [] if elapsed is None or stopped or reason == 'error' else duration_parts(elapsed)
    label = 'Stopped' if stopped else 'Failed' if reason == 'error' else 'Completed' if not duration else 'Completed in '
    return {'label': label, 'duration': duration}

alphabet = ['a', ' ', '\t', '\n']
cases = {''}
for n in range(1, 7):
    for tup in itertools.product(alphabet, repeat=n):
        cases.add(''.join(tup))
# Add CR/LF and prose-shaped cases.
cases.update([
    'one\nrest', 'one\n\nsecond\npartial', 'one\n  \n\t\nsecond\nrest', '  \n\nreal\ntail',
    'a\r\n\r\nb\ntail', 'a\r\n \r\nb\r\ntail', '\r\n\r\nreal\ntail', 'one\n\nsecond\n\nthird\npartial',
    '**bold**\nrest', ' leading \n\nnext\ntail', 'αβ\n\nγδ\nrest'
])
reasoning_cases = [
    '', 'hello', '<', '<s', '<signature', '<signature>', '<signature>partial', '<other>x',
    '<signature>x</signature>body', '<signature>x</signature>\n\nbody', '<signature>x</signature>\r\nbody',
    '<signature>x</signature>\n\r\nbody', '<signature></signature>tail', '<signature>x</signature>tail<signature>',
]
random.seed(40)
for _ in range(500):
    cases.add(''.join(random.choice(['a','b',' ','\t','\n','\r\n']) for _ in range(random.randint(0, 24))))

mismatches = []
for text in sorted(cases):
    a = ts_latest_completed_paragraph_first_line(text)
    b = rust_latest_completed_paragraph_first_line(text)
    if a != b:
        mismatches.append({'function': 'latest_completed_paragraph_first_line', 'input': text, 'ts': a, 'rust': b})
for text in reasoning_cases:
    a = ts_reasoning_text(text)
    b = rust_reasoning_text(text)
    if a != b:
        mismatches.append({'function': 'reasoning_text', 'input': text, 'ts': a, 'rust': b})

duration_checks = []
for ms in [-5000, 0, 1, 999, 1000, 48_000, 59_999, 60_000, 61_000, 3_599_000, 3_600_000, 3_661_000]:
    duration_checks.append({'ms': ms, 'parts': duration_parts(ms)})
footer_cases = []
for reason in ['completed', 'max-tokens', 'aborted', 'interrupted', 'error', None]:
    footer_cases.append({'reason': reason, 'decision': footer_decision('closed', reason, 1000, 49000)})
footer_cases.append({'reason': 'completed-open', 'decision': footer_decision('open', 'completed', 1000, 49000)})
footer_cases.append({'reason': 'completed-missing-start', 'decision': footer_decision('closed', 'completed', None, 49000)})

result = {
    'corpus': {'paragraph_cases': len(cases), 'reasoning_cases': len(reasoning_cases), 'duration_cases': len(duration_checks)},
    'pure_helper_mismatches': mismatches,
    'duration_checks': duration_checks,
    'footer_decision_checks': footer_cases,
    'conclusion': 'pure text/duration helper outputs match over corpus' if not mismatches else 'pure helper mismatches found',
}
(OUT / 'mechanical-pure-helper-results.json').write_text(json.dumps(result, indent=2, ensure_ascii=False) + '\n')
print(json.dumps({'mismatches': len(mismatches), 'paragraph_cases': len(cases), 'conclusion': result['conclusion']}, indent=2))
