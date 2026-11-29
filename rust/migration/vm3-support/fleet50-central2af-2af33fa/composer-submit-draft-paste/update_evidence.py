#!/usr/bin/env python3
"""Refresh runtime and artifact-guide sections in evidence.md from result.json."""
import datetime,json,pathlib,re
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/composer-submit-draft-paste')
result=json.loads((ART/'result.json').read_text())
rt=result['runtime']
verify=json.loads((ART/'binary-verification.json').read_text())
lines=[]
lines.append('## Runtime freshness and serialization\n')
lines.append('')
lines.append('The fresh fleet50 manifest appeared after the initial static-analysis polling period. `binary-verification.json` records exact verification before launch:')
lines.append('')
lines.append(f"- Manifest candidate commit `{verify['manifest']['candidate_commit']}` matches the required candidate: `{verify['candidate_commit_matches']}`.")
for name in ('dsh','dsh-gpui'):
    b=verify['binaries'][name]
    lines.append(f"- `{name}` sha256 `{b['sha256']}` matches manifest: `{b['sha256_matches']}`; size match `{b['size_matches']}`; mtime `{b['mtime_utc']}` matches manifest: `{b['mtime_matches_manifest']}`.")
lines.append(f"- Binary build time: `{verify['binary_built_at']}`.")
lines.append('')
if rt['performed']:
    lines.append('Runtime was performed under the mandatory shared lock:')
    lines.append('')
    lines.append(f"- Lock `/tmp/dsh50-runtime-lock` acquired: `{rt['lock_acquired']}`; owner/pid were written by `runtime_validate.py` and removed after process-tree cleanup.")
    lines.append(f"- Launch time: `{rt['launch_timestamp']}`; first screenshot `{rt['first_screenshot_timestamp']}`; last screenshot `{rt['last_screenshot_timestamp']}`; count `{rt['screenshot_count']}`.")
    obs=rt.get('observations',{})
    lines.append(f"- Unicode paste probe durable user text contained raw U+FFFC/U+E100 placeholders: `{obs.get('unicode_probe_submitted_raw_placeholders')}` (oracle would submit `AB`).")
    lines.append(f"- Freeze probe durable submitted text was exactly `FLEET50 freeze probe` without the post-Enter drift keystrokes: `{obs.get('freeze_probe_sent_text_exactly_without_drift')}`. Screenshots `05-freeze-180ms.png` and `06-freeze-1580ms.png` are the visual composer-state evidence.")
    lines.append('- Machine-readable runtime details: `runtime-results.json`, `logs/runtime-actions.jsonl`, `logs/dsh-gpui.stdout.log`, `logs/dsh-gpui.stderr.log`; isolated temp profile was deleted by the probe.')
else:
    lines.append('Runtime remained **blocked by serialization**, not substituted:')
    lines.append('')
    lines.append(f"- Status: `{rt['status']}`.")
    lines.append(f"- {rt.get('reason','No runtime process launched.')}")
    lines.append('- `logs/runtime-lock-owners.jsonl` records observed lock ownership. `/tmp/dsh50-runtime-lock` was never stolen; this lane launched no app process and captured no runtime screenshots.')
    lines.append('- Static exact-source evidence below is independently sufficient for the fail verdict; runtime non-use is a coverage limitation, not a pass/fail input.')
lines.append('')
lines.append('The fail conclusions below rest on exact-source static defects' + (' plus the runtime probe where noted.' if rt['performed'] else ' and do not depend on runtime evidence.'))
new='\n'.join(lines)+'\n\n'
p=ART/'evidence.md'
s=p.read_text()
start=s.index('## Runtime freshness and serialization')
end=s.index('## Oracle contract evidence')
s=s[:start]+new+s[end:]
# Refresh artifact guide runtime rows and final timestamp.
s=s.replace('- `runtime-blocked.json` — freshness probes and reason no runtime evidence exists.','- `binary-verification.json`, `build-manifest-copy.json` — exact binary/manifest verification.\n- `runtime-results.json` — runtime probe outcome when present; otherwise absent because the shared lock wait expired.\n- `logs/runtime-lock-owners.jsonl` — observed shared-lock ownership while this lane waited.')
s=s.replace('- `screenshots/` — intentionally empty because no verified fleet50 runtime binary existed.','- `screenshots/` — runtime screenshots when the serialized probe ran; empty if runtime remained lock-blocked.')
s=re.sub(r'Report generated `[^`]+`\.', 'Report generated `'+datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')+'`.', s)
p.write_text(s)
print('evidence updated')
