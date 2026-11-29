#!/usr/bin/env python3
import json, datetime
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/terminal-basic-lifecycle-residual')
def read_json(name,default=None):
    try: return json.loads((ART/name).read_text())
    except Exception: return default
result=read_json('result.json',{})
static=read_json('static-analysis.json',{})
matrix=read_json('pass-fail-matrix.json',{'rows':[]})
verification=read_json('binary-verification.json',{})
runtime=result.get('runtime',{})
defects=result.get('defects') or static.get('defects') or []
now=datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z')
lines=[]
lines += [
'# fleet58 terminal basic lifecycle residual validation','',
'- Lane: `terminal-basic-lifecycle-residual`',
'- Exact candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b`',
'- Immediate baseline treated as prior evidence only: fleet57 central `4265dcaee0524760e053106a80a1dab890e3831f`',
'- TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`',
f'- Evidence rendered at: `{now}`',
f'- Verdict: **{result.get("status","incomplete")}**; defects: **{result.get("defect_count",len(defects))}**','',
'## Runtime/binary freshness','',
f'- Manifest copied to `build-manifest-copy.json`; candidate `{verification.get("candidate_commit")}` built at `{verification.get("built_at")}`.',
]
for name,meta in (verification.get('files') or {}).items():
    lines.append(f'- `{name}`: sha256 match `{meta.get("sha256_match")}`, size match `{meta.get("size_match")}`, path `{meta.get("path")}`, sha256 `{meta.get("sha256")}`, mtime `{meta.get("mtime")}`.')
lines += [
'',
'Launch-time evidence is in `ready-host1.json`, `ready-host2.json`, `logs/lock-acquired-at.txt`, `logs/host*-launch-requested-at.txt`, `logs/host*-ready-at.txt`, and `runtime-summary.json`. Screenshot disposition is `screenshots/NOT-RUN.txt`.',
'',
'## Exact-candidate change control vs fleet57','',
'`terminal-relevant-diff-check.txt` records the mechanical diff over terminal-relevant paths. The terminal-controller crate, integrated `terminal.rs`, ui-sidebar-terminal sources, gateway `stream_server.rs`, and webhost `remote_mux.rs` are unchanged. `main.rs` and `backend.rs` changed for other fleet58 surfaces (browser/WebKit and streaming/workspace planes), so this lane did **not** treat whole-file identity as proof.',
'',
'Terminal-specific mechanical identity was checked instead: `gpui-terminal-function-stability.json` shows all six integrated terminal lifecycle/input/roster functions byte-identical after line shifts; `gpui-terminal-render-block-stability.json` shows the complete integrated terminal render block byte-identical after its shift from fleet57 line 15775 to candidate line 15915; `backend-terminal-function-stability.json` shows all nine backend terminal RPC functions byte-identical after line shifts. The hunk overlap in `static-mechanical-checks.json` is caused by inserted browser/WebKit code adjacent to terminal lifecycle code, not by a terminal-code edit.',
'',
'This is not a blind copy of fleet57 conclusions: every defect token/integration absence below was rechecked with `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:<path>` in `static-mechanical-checks.json`/`static-grep-checks.txt`, and the oracle checkout was mechanically token-checked in `oracle-mechanical.json`.',
'',
'## Runtime wire summary',''
]
if runtime:
    e=runtime.get('terminal_e2e') or {}
    l=runtime.get('lifecycle') or {}
    a=runtime.get('attach_abort') or {}
    lines += [
      f'- Runtime status `{runtime.get("runtime_status")}`; lock acquired `{runtime.get("lock_acquired_at")}`, released `{runtime.get("lock_released_at")}`; probe exits `{runtime.get("probe_exits")}`.',
      f'- Host launch times: host1 requested `{runtime.get("host1_launch_requested_at")}`, ready `{runtime.get("host1_ready_at")}`; host2 requested `{runtime.get("host2_launch_requested_at")}`, ready `{runtime.get("host2_ready_at")}`.',
      f'- Shell discovery order `{e.get("shell_names")}` / paths `{e.get("shell_paths")}`; terminal created with `{e.get("created_shell_name")}` at `{e.get("created_shell_path")}`.',
      f'- Create idempotency `{e.get("idempotent_equal")}`; attach writable snapshot `{e.get("snapshot_writable")}`; input ack sequence `{e.get("input_ack_sequence")}`; output marker seen `{e.get("output_marker_seen")}` at sequence `{e.get("output_marker_sequence")}`; resize ack `{e.get("resize_ack_sequence")}`; sequence-gap error frames `{e.get("gap_error_frame_count")}`; list count after close `{e.get("list_after_close_count")}`.',
      f'- Ordering probe created `{l.get("ordering_created")}` but listed `{l.get("ordering_listed")}`; matches `{l.get("ordering_matches")}`. Explicit close remaining `{l.get("ids_after_explicit_close")}`; exited-close remaining `{l.get("exited_close_remaining_ids")}`.',
      f'- Restart/process cleanup: host alive after SIGTERM wait `{l.get("host_alive_after_sigterm_wait")}`, direct child survivors `{l.get("direct_child_survivor_count")}`, post-restart terminal count `{l.get("postrestart_count")}`; close/create race leaks `{l.get("race_leak_count")}` over `{l.get("race_iterations")}` iterations.',
      f'- Abrupt attach drop: release state broadcast `{a.get("state_broadcast")}`, frames `{a.get("frame_count")}`.',
    ]
else:
    lines.append('- Runtime not completed; see `runtime-blocked.json` if present.')
lines += ['','## Runtime implementation note','',
'Host stderr contains legacy-package warnings, including a terminal-controller legacy-module warning. That warning does not make the observed terminal RPC path oracle JavaScript: exact candidate `rust/apps/web/src/backend.rs` line 2326 owns `Arc<TerminalController<LocalTerminalRuntime>>`, lines 2599-2602 construct it, and lines 3586-3740 route terminal RPCs through it. All nine backend terminal RPC functions are byte-identical to fleet57 after line shifts. The fresh wire observations themselves contradict oracle JS behavior and match the Rust defects: shell discovery returned alphabetical `bash,zsh` rather than oracle default-first `zsh,bash`; terminal/list order was permuted; and abrupt attachment drop produced no release broadcast.',
'',
'## Oracle comparison anchor points','',
'- `packages/api/terminal-controller/src/shells.ts:48-76`: insertion-ordered `Map`, documented default-first discovery.',
'- `packages/api/terminal-controller/src/client/index.ts:181-184`: client falls back to `result.value[0]` as selected shell.',
'- `packages/api/terminal-controller/src/terminal.ts:108-120`: attach `finally` removes follower, clears controller, broadcasts state, returns uplink, and joins input.',
'- `packages/api/terminal-controller/src/index.ts:178-183`: host list reads insertion-ordered JavaScript `Map` values; `278-301` watch uses `finally` listener cleanup; `222-243` agent capacity/reservation is un-interleaved in the JS runtime; `409-432` publishes owner pending before allocation awaits.',
'- `packages/api/terminal-controller/src/client/model.ts:124-134`: retry computation plus creation/loading coalescing; `327-343`: dispose awaits detached cleanup.',
'- `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-64`: replacement-tab and missing-terminal recovery UI; `100-121`: xterm instance supplies input encoding and output selection/copy behavior.',
'- `packages/client/ui-sidebar-terminal/src/client/index.ts:113-125`, `packages/client/ui-sidebar-right/src/client/service.ts:453-464`, `packages/client/ui-sidebar-terminal/src/client/index.ts:76-78`: roster close-handler chain.',
'',
'Exact numbered excerpts are in `oracle-source-extracts.txt`; exact Rust candidate excerpts are in `static-source-extracts.txt`.',
'',
'## Defects at exact candidate 725e33f',''
]
for d in defects:
    lines += [
      f'### {d.get("id")} — {d.get("title")}','',
      f'- fleet45 overlap classification: **{d.get("fleet45_overlap_classification") or d.get("fleet45_overlap")}**; fleet58 status: **{d.get("fleet58_status","residual")}**; severity `{d.get("severity")}`; evidence `{d.get("status")}`.',
      f'- Rust exact-candidate evidence: {d.get("rust")}',
      f'- Oracle evidence: {d.get("oracle")}',
      f'- Reproduction: {d.get("reproduction")}',
      f'- Current-candidate verification: {d.get("fleet58_verification","see static mechanical evidence")}', ''
    ]
lines += ['## Pass/fail matrix','']
for row in matrix.get('rows',[]):
    lines.append(f'- `{row.get("result")}` **{row.get("surface")}** — {row.get("evidence")}' + (f' (`{row.get("defect")}`)' if row.get('defect') else ''))
lines += ['','## Fixed/pass rows','',
'- **T45-9 remains fixed/pass-static**: `model.rs` is byte-identical to fleet57 and close joins `operation_lock` before `remote.close` at exact candidate lines 705-710.',
'- Sidebar localized terminal copy keys remain present in `rust/crates/client/ui-sidebar-terminal/src/units/u168c/locales.rs` lines 53-114 (`terminal-locales-extract.txt`).',
'- Single scaled cursor presentation remains pass-static: one `cursor_fill` use path at `main.rs:16057-16129`, with no second inner cursor evidence.',
'',
'## Artifact guide','',
'- `result.json`, `runtime-summary.json`, `pass-fail-matrix.json`: machine-readable verdicts.',
'- `binary-verification.json`, `build-manifest-copy.json`, `runtime-launch-shape.txt`, `legacy-payload-generation-summary.json`: binary freshness and launch shape.',
'- `runtime-terminal-e2e.jsonl`, `runtime-attach-abort.jsonl`, `runtime-lifecycle-probes.jsonl`, `runtime-events-host*.jsonl`: runtime wire/control evidence, with large terminal-cell matrices redacted to hashes/sizes/prefixes when present.',
'- `static-analysis.json`, `static-mechanical-checks.json`, `static-source-extracts.txt`, `static-grep-checks.txt`, `terminal-file-stability.json`, `gpui-terminal-function-stability.json`, `gpui-terminal-render-block-stability.json`, `backend-terminal-function-stability.json`, `additional-file-stability.json`, `terminal-relevant-diff-check.txt`: exact-candidate Rust evidence.',
'- `oracle-mechanical.json`, `oracle-source-extracts.txt`, `terminal-locales-extract.txt`: oracle/localization evidence.',
'- `exact-commands.txt`, `commands.log`, `logs/`, `screenshots/NOT-RUN.txt`, `screenshot-disposition.json`: commands, timestamps, lock evidence, probe output, small Host logs, screenshot disposition/time, and cleanup time.',
]
(ART/'evidence.md').write_text('\n'.join(lines)+'\n')
print('wrote evidence.md')
