#!/usr/bin/env python3
import hashlib
import json
import pathlib
from datetime import datetime

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/double-escape-cancel-residual')
actions = [json.loads(line) for line in (ART / 'runtime-actions.jsonl').read_text().splitlines() if line.strip()]
session = json.loads((ART / 'session-analysis.json').read_text())
by_action = {}
for row in actions:
    by_action.setdefault(row['action'], []).append(row)

def first(action):
    return (by_action.get(action) or [{}])[0]

def summary_rows(label):
    return [row.get('summary') for row in actions if row.get('action') == label]

def parse_utc(value):
    return datetime.fromisoformat(value.replace('Z', '+00:00'))

def escape_rows(label, phase):
    return [row for row in actions if row.get('action') == phase and row.get('label') == label]

def interval_ms(first_label, second_label, phase):
    a = escape_rows(first_label, phase)
    b = escape_rows(second_label, phase)
    if not a or not b:
        return None
    return round((parse_utc(b[0]['utc']) - parse_utc(a[0]['utc'])).total_seconds() * 1000, 3)

def escape_time(label, phase='escape_before'):
    rows = escape_rows(label, phase)
    return rows[0]['utc'] if rows else None

screenshots = []
for row in by_action.get('screenshot', []):
    screenshots.append({k: row.get(k) for k in ('file', 'sha256', 'bytes', 'utc', 'window', 'window_id')})

quick = (summary_rows('quick_double_escape_summary') or [{}])[0]
expiry = (summary_rows('expiry_generation_summary') or [{}])[0]
pointer = (summary_rows('pointer_reset_summary') or [{}])[0]
pre = (summary_rows('pre_escape_summary') or [{}])[0]

quick_intervals = {
    'before_to_before_ms': interval_ms('quick-first', 'quick-second-inside-500ms', 'escape_before'),
    'after_to_after_ms': interval_ms('quick-first', 'quick-second-inside-500ms', 'escape_after'),
}
first_before = escape_time('quick-first', 'escape_before')
second_after = escape_time('quick-second-inside-500ms', 'escape_after')
if first_before and second_after:
    quick_intervals['first_before_to_second_after_ms'] = round((parse_utc(second_after) - parse_utc(first_before)).total_seconds() * 1000, 3)
else:
    quick_intervals['first_before_to_second_after_ms'] = None

expiry_timestamps = {
    'first_before': escape_time('expiry-first'),
    'second_before': escape_time('expiry-second-after-default-500ms'),
    'third_before': escape_time('expiry-third-within-new-interval'),
}

if first('lock_timeout'):
    runtime_status = 'blocked-lock-timeout'
elif first('runtime_exception'):
    runtime_status = 'driver-exception'
elif first('runtime_done'):
    runtime_status = 'completed'
else:
    runtime_status = 'incomplete'

quick_cancelled = bool(quick.get('turn_end_reasons'))
expiry_cancelled = bool(expiry.get('turn_end_reasons'))
final_cancelled = bool(session.get('turn_end_reasons')) or bool(session.get('assistant_interrupted'))
if quick_cancelled:
    runtime_result = 'quick double-Escape produced turn/end or interruption evidence'
elif expiry_cancelled:
    runtime_result = 'quick double-Escape did not cancel, but the expiry/rearm probe produced turn/end evidence'
elif final_cancelled:
    runtime_result = 'quick and expiry probes did not cancel; later final session evidence contains turn/end or interruption'
else:
    runtime_result = 'no cancellation after quick double-Escape, expiry/generation sequence, or pointer-reset probe; turn 1 had no turn/end when the process tree was killed'

if pre.get('streaming_visible'):
    streaming_caveat = 'The probe detected visible assistant-stream glyph pixels in the transcript before Escape and also had turn/start, step/start, and request/header for a long-output model request. Durable partial chunks are still not written before completion/interruption in this session format, so the pixel probe is the direct first-token evidence.'
else:
    streaming_caveat = 'The session had turn/start, step/start, and request/header for a long-output model request, but the pixel probe did not independently confirm visible first-token streaming before Escape. Durable partial chunks are not written before completion/interruption in this format.'

runtime = {
    'runtime_status': runtime_status,
    'binary_built_at': json.loads((ART / 'build-manifest-copy.json').read_text()).get('built_at'),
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
        'streaming_visible': pre.get('streaming_visible'),
        'streaming_visible_pixels': pre.get('streaming_visible_pixels'),
        'quick_escape_intervals_ms': quick_intervals,
        'quick_escape_turn_end_reasons': quick.get('turn_end_reasons'),
        'quick_escape_assistant_interrupted': quick.get('assistant_interrupted'),
        'expiry_probe_turn_end_reasons': expiry.get('turn_end_reasons'),
        'expiry_probe_timestamps': expiry_timestamps,
        'expiry_probe_skipped': bool(first('expiry_probe_skipped_turn_already_ended')),
        'pointer_probe_turn_end_reasons': pointer.get('turn_end_reasons'),
        'pointer_probe_skipped': bool(first('pointer_probe_skipped_turn_already_ended')),
        'final_turn_end_reasons': session.get('turn_end_reasons'),
        'final_assistant_interrupted': session.get('assistant_interrupted'),
        'final_total_events': session.get('total_events'),
        'runtime_result': runtime_result,
        'streaming caveat': streaming_caveat,
    },
    'screenshots': screenshots,
    'identical_post_escape_screenshot_sha256': len({s['sha256'] for s in screenshots if s['file'] and s['file'].startswith(('03-', '04-', '05-', '06-'))}) == 1 if screenshots else None,
}
(ART / 'runtime-summary.json').write_text(json.dumps(runtime, indent=2, sort_keys=True) + '\n')

hashes = {}
for path in sorted(ART.iterdir()):
    if path.is_file() and path.stat().st_size < 5_000_000 and path.name != 'artifact-hashes.json':
        hashes[path.name] = {'sha256': hashlib.sha256(path.read_bytes()).hexdigest(), 'bytes': path.stat().st_size}
(ART / 'artifact-hashes.json').write_text(json.dumps(hashes, indent=2, sort_keys=True) + '\n')
print(json.dumps({'runtime_status': runtime_status, 'screenshots': len(screenshots), 'quick_cancelled': quick_cancelled, 'final_cancelled': final_cancelled}, sort_keys=True))
