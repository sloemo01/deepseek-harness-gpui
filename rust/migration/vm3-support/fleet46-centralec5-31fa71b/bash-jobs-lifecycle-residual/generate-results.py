import datetime
import json
import pathlib

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/bash-jobs-lifecycle-residual')
F45 = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/bash-jobs-lifecycle-residual')
NOW = datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00', 'Z')
COMMIT = '31fa71b4669701467269b310d760e99e69779a77'
FLEET45 = '94dca89161d346718661593dcac0d0b06be36273'
ORACLE = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
MANIFEST_BUILT = '2026-11-29T06:28:47.371348+00:00'

check_map = {
    'BASH-SCHEMA-BACKGROUND': ['schema-background-and-output-contract'],
    'BASH-BG-ACK-TEXT': ['background-acknowledgement-render'],
    'BASH-CWD-PROJECTION': ['spill-cwd-env-contract'],
    'BASH-ENV-BUILTINS': ['spill-cwd-env-contract'],
    'BASH-SPILL-LOSS': ['spill-cwd-env-contract'],
    'JOBS-OUTPUT-CONCURRENCY': ['job-output-concurrency'],
    'JOBS-WAITER-LEAK': ['wait-user-steer-cleanup'],
    'JOBS-ERROR-IDENTITY': ['job-error-identity'],
    'PROC-KILL-ESCALATION': ['kill-lockout-and-process-control'],
    'JOBS-PRODUCTION-NOTICE-WIRING': ['production-completion-notice-wiring'],
    'BASH-TIMEOUT-PROMOTION-MISSING': ['foreground-timeout-promotion'],
    'JOBS-KILL-LOCKOUT': ['kill-lockout-and-process-control'],
    'PROC-PROCESS-GROUP-ESCAPE': ['kill-lockout-and-process-control'],
    'JOBS-BASH-OUTCOME-DETAIL': ['bash-terminal-outcome-detail'],
}

defects = json.load(open(F45 / 'defects.json'))
for d in defects:
    d['fleet45_classification'] = 'residual'
    d['classification'] = 'residual'
    d['fleet46_reverified_at_candidate'] = COMMIT
    d['fleet46_mechanical_checks'] = check_map.get(d['id'], [])
    d['fleet46_evidence'] = [
        'static-mechanical-checks.json',
        'behavior-region-continuity.json',
        'blob-continuity.json',
        'excerpts/rust-production-bash-direct.txt',
        'excerpts/rust-jobs.txt',
        'excerpts/rust-job-wait.txt',
        'excerpts/rust-job-registry.txt',
    ]
    if d['id'] == 'JOBS-PRODUCTION-NOTICE-WIRING':
        d['candidate_refs'] = [
            'rust/apps/dsh/src/desktop.rs:182-190',
            'rust/apps/dsh/src/desktop_remote.rs:667-690',
            'rust/apps/web/src/backend.rs:2848-2874',
            'rust/apps/web/src/backend.rs:3112-3119',
            'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:467-503',
            'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:511-630',
        ]
        d['actual'] = 'GPUI desktop still uses BrowserBackend::open, which directly calls register_tool_jobs_tools. That helper deliberately registers only the three tools; no production direct path installs the prompt section, inbox/session observers, ToolJobsController.handle_event subscription, or deliver_settlement. The backend registry subscription at candidate lines 2848-2874 only forwards API/UI job events. Central ec5 added title/model-selection composition nearby but did not alter this jobs wiring.'
(ART / 'defects.json').write_text(json.dumps(defects, indent=2) + '\n')

matrix = [
 {'id':'BG-01','surface':'run_in_background schema advertisement and output schema','status':'fail','classification':'residual','defect':'BASH-SCHEMA-BACKGROUND','oracle':'tool-bash/src/index.ts:414-512','rust':'backend.rs:2257-2282'},
 {'id':'BG-02','surface':'background start acknowledgement','status':'fail','classification':'residual','defect':'BASH-BG-ACK-TEXT','oracle':'tool-bash/src/index.ts:514-520','rust':'backend.rs:1607-1656,2330-2341'},
 {'id':'BG-03','surface':'job registration, owner, output pump, durable registered/settled records','status':'pass-static-with-residuals','classification':'partial-pass','oracle':'jobs-local/src/index.ts:514-700','rust':'backend.rs:2147-2255; registry.rs:514-700','notes':'Core registry/pump path is present and byte-identical to fleet45; outcome/kill/notice defects remain separate.'},
 {'id':'BG-04','surface':'job_output consuming cursor/result delivery','status':'pass-static-with-residuals','classification':'partial-pass','oracle':'jobs-local/src/index.ts:481-498; tool-jobs/src/index.ts:460-545','rust':'registry.rs:729-752; jobs_factories.rs:732-760','notes':'Cursor/result mechanics exist and are byte-identical to fleet45; concurrency/wait/error defects remain separate.'},
 {'id':'BG-05','surface':'job_output concurrency contract','status':'fail','classification':'residual','defect':'JOBS-OUTPUT-CONCURRENCY'},
 {'id':'BG-06','surface':'wait release and exactly-once completion settlement','status':'fail','classification':'residual','defect':'JOBS-WAITER-LEAK'},
 {'id':'BG-07','surface':'job tool error identity and kill failure propagation','status':'fail','classification':'residual','defect':'JOBS-ERROR-IDENTITY'},
 {'id':'BG-08','surface':'completion notices and jobs system prompt in GPUI production composition','status':'fail','classification':'residual','defect':'JOBS-PRODUCTION-NOTICE-WIRING'},
 {'id':'BG-09','surface':'foreground timeout promotion into background job','status':'fail','classification':'residual','defect':'BASH-TIMEOUT-PROMOTION-MISSING'},
 {'id':'BG-10','surface':'job_kill reaches running process','status':'fail','classification':'residual','defect':'JOBS-KILL-LOCKOUT'},
 {'id':'BG-11','surface':'SIGTERM-to-SIGKILL termination escalation','status':'fail','classification':'residual','defect':'PROC-KILL-ESCALATION'},
 {'id':'BG-12','surface':'process-tree/managed-range termination','status':'fail','classification':'residual','defect':'PROC-PROCESS-GROUP-ESCAPE'},
 {'id':'BG-13','surface':'background bash terminal outcome detail in job_output/job_list/notices','status':'fail','classification':'residual','defect':'JOBS-BASH-OUTCOME-DETAIL'},
 {'id':'BG-14','surface':'large-output spill path/drop notices for foreground and job output','status':'fail','classification':'residual','defect':'BASH-SPILL-LOSS'},
 {'id':'BG-15','surface':'background/foreground cwd projection feeding bash jobs','status':'fail','classification':'residual','defect':'BASH-CWD-PROJECTION'},
 {'id':'BG-16','surface':'managed DSH_* environment in bash jobs','status':'fail','classification':'residual','defect':'BASH-ENV-BUILTINS'},
]
(ART / 'matrix.json').write_text(json.dumps({'generated_at': NOW, 'candidate_commit': COMMIT, 'matrix': matrix, 'status_counts': {'fail': 14, 'pass-static-with-residuals': 2}}, indent=2) + '\n')

summary = 'All 14 fleet45 bash/jobs lifecycle defects remain residual at exact candidate 31fa71b4669701467269b310d760e99e69779a77. Candidate backend.rs is not byte-identical to fleet45 because central ec5/title/model-selection composition and tests changed it, but the complete bash behavior implementation region (lines 1603-2448) is byte-identical, the BrowserJobsRegistryFacade behavior region is byte-identical after a one-line shift, and every other behavior-owning jobs/composition file is byte-identical. Static exact-candidate oracle comparison remains decisive: schema/ack mismatch, no production completion-notice/prompt wiring, no foreground timeout promotion, job_output unsafe concurrency, waiter leaks, error identity loss, kill mutex lockout, no SIGTERM escalation or process-group/tree termination, missing spill paths, wrong terminal outcome detail, and cwd/environment divergence. Runtime was not launched because static evidence is decisive and the fleet runtime lock remained occupied by other lanes; no lock was stolen.'
result = {
 'lane': 'bash-jobs-lifecycle-residual',
 'status': 'fail',
 'generated_at': NOW,
 'central_commit': COMMIT,
 'candidate_commit': COMMIT,
 'fleet45_central_commit': FLEET45,
 'oracle_commit': ORACLE,
 'binary_built_at': '',
 'binary_manifest_built_at': MANIFEST_BUILT,
 'runtime_status': 'not-run/static-only: exact-candidate static oracle comparison is independently decisive. The manifest candidate and both sha256/size values matched. /tmp/dsh46-runtime-lock was occupied at the initial mkdir attempt and remained occupied by other fleet46 lanes at final check, so no dsh/dsh-gpui process was launched and no lock was stolen.',
 'defect_count': len(defects),
 'classification_counts': {'residual': len(defects), 'new': 0, 'fixed': 0, 'stale': 0},
 'matrix_status_counts': {'fail': 14, 'pass-static-with-residuals': 2},
 'summary': summary,
 'artifact_dir': str(ART),
 'matrix_file': 'matrix.json',
 'defects_file': 'defects.json',
}
(ART / 'result.json').write_text(json.dumps(result, indent=2) + '\n')

commands = '''# Exact validation commands and command classes used by this lane
# All source reads were read-only git object accesses against the exact candidate; the parent checkout branch was never switched.

mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/bash-jobs-lifecycle-residual
cat /Users/devin/dsh-fleet46-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet46-runtime/dsh /Users/devin/dsh-fleet46-runtime/dsh-gpui
stat -f '%N %m %Sm %z' /Users/devin/dsh-fleet46-runtime/dsh /Users/devin/dsh-fleet46-runtime/dsh-gpui
if mkdir /tmp/dsh46-runtime-lock 2>/dev/null; then echo acquired; echo 'lane=bash-jobs-lifecycle-residual pid='"$$"' acquired_at='"$(date -u +%Y-%m-%dT%H:%M:%SZ)" > /tmp/dsh46-runtime-lock/owner; else echo occupied; cat /tmp/dsh46-runtime-lock/owner 2>/dev/null; fi
# result: occupied; owner then was lane=bash-foreground-env-cwd pid=72089 acquired_at=2026-11-29T06:34:51Z; initial attempt timestamp was not captured
git -C /Users/devin/repos/deepseek-harness-gpui rev-parse --verify 31fa71b4669701467269b310d760e99e69779a77^{commit}
git -C /Users/devin/repos/deepseek-harness-gpui diff --stat 94dca89161d346718661593dcac0d0b06be36273 31fa71b4669701467269b310d760e99e69779a77 -- rust/apps/web/src/backend.rs rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs rust/crates/jobs/jobs-local/src/units/u039c/registry.rs rust/apps/dsh/src/desktop.rs rust/apps/dsh/src/desktop_remote.rs rust/crates/client/ui-jobs/src/units/u158a/views.rs
git -C /Users/devin/repos/deepseek-harness-gpui diff --unified=30 94dca89161d346718661593dcac0d0b06be36273 31fa71b4669701467269b310d760e99e69779a77 -- rust/apps/web/src/backend.rs
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
python3 /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/bash-jobs-lifecycle-residual/generate-evidence.py
python3 /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/bash-jobs-lifecycle-residual/generate-results.py
if [ -d /tmp/dsh46-runtime-lock ]; then echo 'lock still present'; cat /tmp/dsh46-runtime-lock/owner 2>/dev/null; else echo 'lock currently absent'; fi
# final result: lock present; owner lane=memory-payload-node-attribution pid=74244 acquired=2026-11-29T06:38:03Z
'''
(ART / 'commands.log').write_text(commands)

# Evidence narrative.
def_section = []
for d in defects:
    def_section.append(f"### {d['id']} — residual, {d['severity']}\n\n{d['title']}.\n\n- Oracle: {', '.join(d['oracle_refs'])}\n- Candidate: {', '.join(d['candidate_refs'])}\n- Expected: {d['expected']}\n- Actual: {d['actual']}\n- Reproduction: {d['reproduction']}\n- fleet46 mechanical checks: {', '.join(d['fleet46_mechanical_checks']) or 'see matrix'}\n")
evidence = f'''# fleet46 bash jobs lifecycle residual validation

- Lane: `bash-jobs-lifecycle-residual`
- Candidate: `{COMMIT}`
- fleet45 comparison candidate: `{FLEET45}`
- TypeScript oracle checkout: `{ORACLE}`
- Verdict: **fail — 14 residual defects, 0 fixed, 0 stale, 0 new**
- Runtime: **not launched / static-only**. Exact-candidate static comparison is independently decisive. `/tmp/dsh46-runtime-lock` was occupied at the initial mkdir attempt and remained occupied by other fleet46 lanes at final check; no lock was stolen, no process tree was launched, and no screenshots exist.

## Runtime-binary freshness

`/Users/devin/dsh-fleet46-runtime/build-manifest.json` names candidate `{COMMIT}` and built-at `{MANIFEST_BUILT}`. Both binary sha256 and size values match the manifest exactly:

- `dsh`: `f1803e31c156f1609ae8795fe2b253b7c21f2eeb7aa4eff26570159df286fa16`, 60,176,688 bytes, manifest mtime `2026-11-29T06:28:47.220819+00:00`
- `dsh-gpui`: `d94054d5f1d3d0ea73369d200ea4ad7a505a5bfdfe6d3a1dab4ad517bba1885b`, 58,968,816 bytes, manifest mtime `2026-11-29T06:28:47.279943+00:00`

Because no binary was launched, `binary_built_at` is intentionally empty in `result.json`; `binary_manifest_built_at` records the verified manifest build time.

## What changed since fleet45 — and what did not

Unlike fleet45, `rust/apps/web/src/backend.rs` is **not** byte-identical at this candidate. The exact diff in `candidate-backend-diff-scope.txt` shows central ec5/title/model-selection composition additions (`_title_plane`, `ModelSelectionProjectionUnit`, title installation/facade wiring) plus ignored real-NIM tests. It does not alter the bash/jobs behavior implementation.

`behavior-region-continuity.json` mechanically proves:

- `rust/apps/web/src/backend.rs` lines 1603-2448 — the complete bash renderer/temp-file/cwd/process/job/schema/execute implementation — are byte-identical to fleet45, sha256 `f843d0e85c027938...` region prefix recorded in JSON.
- `BrowserJobsRegistryFacade` old lines 2827-2951 versus candidate lines 2828-2952 are byte-identical after the one-line struct-field shift.
- The exact production statements registering `tool-jobs`, native bash with `Some(jobs_service.clone())`, and `register_tool_jobs_tools` remain present.
- These files are byte-identical to fleet45: `jobs_factories.rs`, `execute.rs`, `registry.rs`, `desktop_remote.rs`, `desktop.rs`, and the UI jobs view file.

Therefore the fleet45 conclusions were not copied blindly: each mismatch below was rechecked at exact candidate source against the same oracle checkout, while the candidate diff was inspected to rule out a hidden lifecycle fix.

## Production path under test

The GPUI production path remains the direct BrowserBackend command plane:

1. `rust/apps/dsh/src/desktop.rs:182-190` calls `install_desktop_remote`.
2. `rust/apps/dsh/src/desktop_remote.rs:667-690` opens `dsh_app_web::backend::BrowserBackend::open`.
3. `rust/apps/web/src/backend.rs:3112-3119` attaches a jobs controller, registers direct native bash, and calls `register_tool_jobs_tools`.
4. `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:467-503` implements that helper as tool registration only.
5. The full plugin wiring at `jobs_factories.rs:511-630` is not used by this direct production path.

`backend.rs:2848-2874` subscribes to the registry only to convert job events into API/UI broadcasts. It never invokes `ToolJobsController.handle_event` or `deliver_settlement` and does not install the jobs system-prompt section.

## Pass/fail matrix

| Row | Surface | Result | Defect |
|---|---|---:|---|
| BG-01 | run_in_background schema/output schema | fail | BASH-SCHEMA-BACKGROUND |
| BG-02 | background start acknowledgement | fail | BASH-BG-ACK-TEXT |
| BG-03 | registration/owner/output pump/durable records | pass-static-with-residuals | — |
| BG-04 | consuming cursor/result delivery mechanics | pass-static-with-residuals | — |
| BG-05 | job_output concurrency | fail | JOBS-OUTPUT-CONCURRENCY |
| BG-06 | wait release/exactly-once settlement | fail | JOBS-WAITER-LEAK |
| BG-07 | error identity/kill failure propagation | fail | JOBS-ERROR-IDENTITY |
| BG-08 | completion notices/system prompt wiring | fail | JOBS-PRODUCTION-NOTICE-WIRING |
| BG-09 | timeout promotion | fail | BASH-TIMEOUT-PROMOTION-MISSING |
| BG-10 | kill reaches process | fail | JOBS-KILL-LOCKOUT |
| BG-11 | SIGTERM→SIGKILL escalation | fail | PROC-KILL-ESCALATION |
| BG-12 | process-tree termination | fail | PROC-PROCESS-GROUP-ESCAPE |
| BG-13 | terminal outcome detail | fail | JOBS-BASH-OUTCOME-DETAIL |
| BG-14 | spill paths/truncation notices | fail | BASH-SPILL-LOSS |
| BG-15 | cwd projection feeding jobs | fail | BASH-CWD-PROJECTION |
| BG-16 | managed DSH_* environment | fail | BASH-ENV-BUILTINS |

Machine-readable rows are in `matrix.json`; full defect records are in `defects.json`; exact expected/actual fragments and dynamic presence checks are in `static-mechanical-checks.json`.

## Defect summaries and reproduction

{chr(10).join(def_section)}
## Classification notes

- `residual` here is relative to fleet45 central028: the external contract still fails at exact candidate `{COMMIT}`.
- No defect is marked fixed: all fourteen fleet45 defect conditions remain mechanically present.
- No defect is marked stale: the direct production path still exists and remains wired the same way.
- No new defect was counted: the candidate backend diff in scope is title/model-selection composition plus tests, not a new bash/jobs lifecycle divergence.
- CWD/env rows overlap the sibling foreground lane but are retained for continuity because fleet45's same lane counted them and they also feed background job execution.

## Artifact index

- `result.json`, `matrix.json`, `defects.json`, `static-mechanical-checks.json`
- `blob-continuity.json`, `behavior-region-continuity.json`, `candidate-backend-diff-scope.txt`
- `binary-verification.json`, `binary-verification.txt`, `runtime-lock.txt`, `timestamps.txt`, `commands.log`
- `generate-evidence.py`, `generate-results.py` — exact small scripts used to assemble evidence/results
- `excerpts/rust-production-bash-direct.txt`
- `excerpts/rust-production-composition.txt`
- `excerpts/rust-jobs.txt`
- `excerpts/rust-job-wait.txt`
- `excerpts/rust-job-registry.txt`
- `excerpts/oracle-bash.txt`
- `excerpts/oracle-jobs.txt`
- `excerpts/oracle-job-registry.txt`
- `excerpts/oracle-process.txt`
- `excerpts/production-notice-wiring-grep.txt`
- `excerpts/production-process-grep.txt`

Only small JSON/text excerpts/logs/scripts are present. No binaries, `node_modules`, dependency payloads, target directories, extraction trees, isolated-home payload caches, screenshots, or runtime state were copied.
'''
(ART / 'evidence.md').write_text(evidence)
print(json.dumps({'generated': NOW, 'defects': len(defects), 'artifact': str(ART)}, indent=2))
