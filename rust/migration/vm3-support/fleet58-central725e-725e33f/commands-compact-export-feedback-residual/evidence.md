# commands-compact-export-feedback-residual — fleet58 validation evidence

Generated: `2026-11-29T14:39:47.265787Z`  
Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b`  
Immediate baseline: fleet57 `4265dcaee0524760e053106a80a1dab890e3831f`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/commands-compact-export-feedback-residual`

## Verdict

**fail** — exact fresh-runtime validation at candidate `725e33f2` found **8** compact/export/feedback defects (`defects.json`). Compact oracle pass: `False`; feedback durable pass: `False`. No fleet57 defect in this lane was fixed; no lane outcome changed.

## Runtime freshness and serialization

- Manifest copy: `build-manifest-copy.json`; verification: `binary-verification.json`, `binary-sha256.txt`.
- Binary built at: `2026-11-29T14:26:27.184922+00:00`; launched at `2026-11-29T14:33:55.675478Z`; ready at `2026-11-29T14:34:12.176967Z`; probe window `2026-11-29T14:34:12.177030Z` through `2026-11-29T14:34:12.192860Z`; shutdown rc `0`.
- `dsh` sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, size `62089632`, exact manifest match. `dsh-gpui` was also hash-verified in `binary-verification.json` but this lane's serialized runtime measurement used `dsh` desktop-host HTTP/Remote surfaces.
- Runtime source `/Users/devin/dsh-central-baea` was exact commit `725e33f29b3c3e336fa9aade145c7de68d95701b` before launch (`runtime-evidence.jsonl`).
- Lock `/tmp/dsh58-runtime-lock` was acquired at `2026-11-29T14:33:55Z` and released at `2026-11-29T14:34:14Z` by lane pid `51904`; exact owner/pid/timestamps are in `lock.log`. Foreign lock owners before and after the measurement were not removed or stolen.
- Screenshot time: none; this is HTTP/Remote transport validation rather than a pixel surface. Temporary payload/home/project state was deleted; only small redacted logs/JSON remain.

## Runtime matrix highlights

- `commands/list` names: `['export', 'feedback', 'permission']`; complete six-command catalog: `False`. This remains an adjacent catalog observation and is not counted in the eight lane defects because `/compact` execution itself was probed and failed for the oracle-incompatible reason below.
- `/compact` result: `Compaction is unavailable because this process has an active compaction, or the agent is not idle.`. Oracle fresh idle session: success `No compactable history yet.`
- `/export` exact success text passed: `True`; `/export anywhere` exact rejection passed: `True`.
- blank `/feedback` exact usage error passed: `True`.
- `/feedback fleet58 validation feedback`: result/error `JS bridge transport error: command invocation failed: session.append is not a function`; `feedback/record` observed `False`.
- unmatched `/cef58-unmatched-command` host `value:null`: `True`; client handling remains wrong by exact source.
- Desktop private cookie export: HEAD `401`, GET `401`, ZIP entries `[]`.
- Ordinary browser cookie after token sign-in: HEAD `500`, GET `500`, body prefix `'session log export failed to read the stored log'`, ZIP valid `False`, entries `[]`.

## Fleet57-to-candidate delta reviewed

The fleet57 baseline was treated as evidence to revalidate, not copied. Exact object comparison is in `relevant-file-object-comparison-fleet57-candidate.json`; stable-marker region comparison is in `relevant-region-comparison-fleet57-candidate.json`. Parent files changed for post-fleet57 live model/session turns, workspace-change/permission work, browser UI work, worker auth/tool metadata, and sandbox rejection handling, but every region that owns this lane's defects is byte-identical to fleet57:

`{
  "backend-live-command-agent": true,
  "backend-execute-slash-command": true,
  "backend-commands-registration": true,
  "node-handle-invoke-command": true,
  "node-serialize-web-route-response": true,
  "gpui-execute-command-line": true,
  "gpui-session-download-row": true,
  "browser-execute-slash-command": true
}`

Runtime evidence above independently re-proved the compact, feedback, unmatched-host, and both export-route outcomes at exact candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`. Therefore fixed since fleet57: `[]`; changed outcomes: `[]`; all eight current defects are residual.

## Fixed/residual classification

Current defects:

| id | classification | finding |
|---|---|---|
| CEF58-01 | residual | /compact fails oracle fresh-idle behavior |
| CEF58-02 | residual | Nonempty /feedback is not durably appended or acknowledged |
| CEF58-03 | residual | Unmatched command admission is dropped in GPUI and browser fallback copy is not oracle-exact |
| CEF58-04 | residual | Successful /export acknowledgement has no oracle command/executed download hook in GPUI or native browser |
| CEF58-05 | residual | GPUI session-menu download writes a fixed overwritten JSON file rather than the oracle ZIP flow |
| CEF58-06 | residual | Export ZIP route does not serve the desktop owner credential as a valid ZIP |
| CEF58-07 | residual | Ordinary authenticated browser cookie export route does not return a valid ZIP |
| CEF58-08 | residual | Archive implementation/transfer is not oracle-equivalent: whole-body buffering/base64 and an in-memory uncompressed v2-only native ZIP |

## Exact source/oracle anchors

Small exact excerpts are in `excerpts/` and indexed by `exact-excerpt-index.json`; mechanical grep facts are in `static-analysis.json` and `static-grep-evidence.txt`. Key candidate anchors:

- `rust/apps/web/src/backend.rs:1876-1921,2952-2995,5812-5858` live command agent/session-log sink, execution, and registration.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:64-113` hollow JSON command-agent projection with no `runMaintenance` or callable `session.append`; `rust/crates/cordis/src/js_bridge/node_worker.rs:6611-6643` direct legacy handler invocation.
- `rust/apps/dsh-gpui/src/main.rs:12188-12209` drops boolean command admission; `rust/crates/api/session-controller/src/units/u003/session.rs:648-671` reduces remote result to `value.is_some()`.
- Correct unmatched mapper exists at `rust/crates/client/ui-commands/src/units/u144b/surface.rs:607-624` but is not wired into GPUI; browser hardcodes non-oracle copy at `rust/crates/client/web/src/browser_app.rs:4147-4194`.
- `rust/apps/dsh-gpui/src/main.rs:20545-20578` writes `$HOME/Downloads/dsh-session-log.json` with `std::fs::write`.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:6651-6679,7118-7148` buffers entire Fetch responses with `arrayBuffer`/base64; `rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:1-12,246-307` builds one uncompressed in-memory ZIP and hard-codes `session.v2.jsonl`; `rust/crates/session-query/session-log-export/src/units/u030b/routes.rs:1-55` is the dormant native route wrapper.
- Oracle anchors: `packages/compaction/command-compact/src/index.ts:60-108`, `packages/compaction/compaction-basic/src/index.ts:425-473`, `packages/feedback/command-feedback/src/index.ts:55-128`, `packages/client/ui-commands/src/client/service.ts:420-478`, `packages/session-query/session-log-export/src/client/index.ts:62-84`, `packages/session-query/session-log-export/src/index.ts:173-234`, `packages/session-query/session-log-export/src/archive.ts:347-425,496-673`, `apps/desktop-host/src/index.ts:150-170`, `packages/host/authentication-desktop/src/index.ts:23-42`.

All compared embedded TypeScript oracle files were byte-identical to the oracle checkout (`candidate-typescript-oracle-file-comparison.json`), so these are migration/composition defects rather than oracle drift.

## Commands and cleanup

Exact scripts/commands are in `commands.log`, `collect_static.py`, `collect_exact_excerpts.py`, `validate_runtime.py`, `run_when_lock_free.py`, and `finalize_fleet58.py`. No product source edit, commit, push, PR, branch switch, cargo build, dependency install, or broad test suite occurred. No binaries, node_modules, payload caches, target dirs, or extraction trees were copied into artifacts.
