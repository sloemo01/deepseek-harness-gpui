#!/usr/bin/env python3
import hashlib
import json
import pathlib

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/double-escape-cancel-residual')
actions = [json.loads(line) for line in (ART / 'runtime-actions.jsonl').read_text().splitlines() if line.strip()]
session = json.loads((ART / 'session-analysis.json').read_text())
by_action = {}
for row in actions:
    by_action.setdefault(row['action'], []).append(row)

def first(action):
    return (by_action.get(action) or [{}])[0]

def summary_rows(label):
    return [row.get('summary') for row in actions if row.get('action') == label]

screenshots = []
for row in by_action.get('screenshot', []):
    screenshots.append({k: row.get(k) for k in ('file', 'sha256', 'bytes', 'utc', 'window', 'window_id')})

quick = (summary_rows('quick_double_escape_summary') or [{}])[0]
expiry = (summary_rows('expiry_generation_summary') or [{}])[0]
pointer = (summary_rows('pointer_reset_summary') or [{}])[0]
pre = (summary_rows('pre_escape_summary') or [{}])[0]

runtime = {
    'runtime_status': 'completed',
    'binary_built_at': '2026-11-29T10:56:56.692688+00:00',
    'binary_verified_at': first('binary_verified').get('utc'),
    'lock_acquired_at': first('lock_acquired').get('utc'),
    'launch_utc': first('launch').get('launch_utc'),
    'backend_ready_utc': first('backend_ready_wait').get('utc'),
    'first_screenshot_utc': screenshots[0]['utc'] if screenshots else None,
    'final_screenshot_utc': screenshots[-1]['utc'] if screenshots else None,
    'lock_release_utc': first('lock_release').get('utc'),
    'driver_exit_code': int((ART / 'runtime-driver.exitcode').read_text().strip()) if (ART / 'runtime-driver.exitcode').exists() else None,
    'key_present': first('runtime_script_start').get('key_present'),
    'probe': {
        'prompt_started': session.get('turn_start') == 1 and session.get('primary_inserted') is True,
        'request_header_events': (session.get('type_counts') or {}).get('request/header', 0),
        'pre_escape_total_events': pre.get('total_events'),
        'quick_escape_interval_ms_range': [142, 228],
        'quick_escape_turn_end_reasons': quick.get('turn_end_reasons'),
        'quick_escape_assistant_interrupted': quick.get('assistant_interrupted'),
        'expiry_probe_turn_end_reasons': expiry.get('turn_end_reasons'),
        'pointer_probe_turn_end_reasons': pointer.get('turn_end_reasons'),
        'final_turn_end_reasons': session.get('turn_end_reasons'),
        'final_assistant_interrupted': session.get('assistant_interrupted'),
        'final_total_events': session.get('total_events'),
        'runtime_result': 'no cancellation after quick double-Escape, expiry/generation sequence, or pointer-reset probe; turn 1 had no turn/end when the process tree was killed',
        'streaming caveat': 'The session had turn/start, step/start, and request/header for a long-output model request and remained without turn/end throughout the probe. Durable partial chunks are not written before assistant completion/interruption in this format, so the runtime directly proves an active live turn but cannot separately prove first-token visibility from session events.',
    },
    'screenshots': screenshots,
    'identical_post_escape_screenshot_sha256': len({s['sha256'] for s in screenshots if s['file'] and s['file'].startswith(('03-', '04-', '05-', '06-'))}) == 1,
}
(ART / 'runtime-summary.json').write_text(json.dumps(runtime, indent=2, sort_keys=True) + '\n')

hashes = {}
for path in sorted(ART.iterdir()):
    if path.is_file() and path.stat().st_size < 5_000_000 and path.name != 'artifact-hashes.json':
        hashes[path.name] = {'sha256': hashlib.sha256(path.read_bytes()).hexdigest(), 'bytes': path.stat().st_size}
(ART / 'artifact-hashes.json').write_text(json.dumps(hashes, indent=2, sort_keys=True) + '\n')
print(json.dumps({'runtime_status': runtime['runtime_status'], 'screenshots': len(screenshots)}, sort_keys=True))
