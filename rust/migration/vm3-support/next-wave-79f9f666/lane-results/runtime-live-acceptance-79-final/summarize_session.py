#!/usr/bin/env python3
"""Extract machine-readable session summary from the isolated-home session log."""
import json, pathlib, subprocess, sys, glob, os

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-79f9f666/lane-results/runtime-live-acceptance-79-final')

def main():
    root = OUT/'isolated-home/profiles/desktop/desktop-backend/sessions'
    files = sorted(root.glob('**/session.v4.jsonl*'), key=lambda p: p.stat().st_mtime) if root.exists() else []
    if not files:
        print(json.dumps({'error': 'no session files'})); return 1
    src = files[-1]
    events = []
    if src.suffix == '.zstd':
        data = subprocess.run(['zstd','-d','-c',str(src)], capture_output=True).stdout.decode()
    else:
        data = src.read_text(errors='replace')
    for line in data.splitlines():
        line = line.strip()
        if not line: continue
        try: events.append(json.loads(line))
        except json.JSONDecodeError: pass
    (OUT/'session.v4.jsonl').write_text('\n'.join(json.dumps(e) for e in events))
    counts = {}
    for e in events:
        counts[e.get('type','?')] = counts.get(e.get('type','?'),0)+1
    assistant_texts, reasoning, usage = [], [], []
    turn_end_reasons, cancel_events, tool_events = [], [], []
    stream_chunks = 0
    for e in events:
        t = e.get('type','')
        d = e.get('data') or {}
        if t == 'assistant/message':
            for c in (d.get('content') or []):
                if c.get('type') == 'text': assistant_texts.append(c.get('text',''))
                if c.get('type') == 'reasoning': reasoning.append(c.get('text',''))
            if d.get('usage'): usage.append(d['usage'])
        if t == 'turn/end': turn_end_reasons.append(d.get('reason'))
        if 'cancel' in t: cancel_events.append({'type':t,'time':e.get('time'),'data':d})
        if 'tool' in t: tool_events.append({'type':t,'time':e.get('time')})
        if 'chunk' in t or 'spliced' in t: stream_chunks += 1
    headers = [e['data'] for e in events if e.get('type')=='request/header']
    summary = {
        'source': str(src.relative_to(OUT/'isolated-home')) if str(src).startswith(str(OUT/'isolated-home')) else str(src),
        'event_count': len(events),
        'event_counts': counts,
        'assistant_text_lengths': [len(t) for t in assistant_texts],
        'assistant_text_tail': [t[-200:] for t in assistant_texts],
        'reasoning_texts': [r[:300] for r in reasoning],
        'reasoning_count': len(reasoning),
        'assistant_usage': usage,
        'turn_end_reasons': turn_end_reasons,
        'cancel_events_present': bool(cancel_events),
        'cancel_events': cancel_events[:10],
        'tool_event_count': len(tool_events),
        'tool_events': tool_events[:20],
        'stream_chunk_event_count': stream_chunks,
        'request_headers': headers,
        'decompressed_copy': 'session.v4.jsonl',
    }
    (OUT/'session-summary.json').write_text(json.dumps(summary, indent=2, sort_keys=True))
    print(json.dumps({'events': len(events), 'cancels': len(cancel_events), 'tools': len(tool_events)}))
    return 0

if __name__ == '__main__':
    sys.exit(main())
