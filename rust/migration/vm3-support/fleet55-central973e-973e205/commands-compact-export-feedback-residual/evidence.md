# commands-compact-export-feedback-residual — fleet55 validation evidence

Generated: `2026-11-29T12:34:25.846403Z`  
Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/commands-compact-export-feedback-residual`

## Verdict

**fail** — exact fresh-runtime validation at candidate `973e2052` confirms the fleet54 missing `commands/execute` transport defect is fixed, but **8** compact/export/feedback defects remain or are newly proven (`defects.json`).

## Runtime freshness and serialization

- Manifest copy: `build-manifest-copy.json`; verification: `binary-verification.json`, `binary-sha256.txt`.
- Binary built at: `2026-11-29T12:16:25.255056+00:00`.
- `dsh` sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`, size `60532864`, exact manifest match.
- Runtime source `/Users/devin/dsh-central-baea` was exact commit before launch (`runtime-evidence.jsonl`).
- Lock `/tmp/dsh55-runtime-lock` acquired `2026-11-29T12:32:07Z`, never stolen, released `2026-11-29T12:32:09Z`; owner/pid evidence in `runner.nohup.log`.
- Launched `/Users/devin/dsh-fleet55-runtime/dsh desktop-host /Users/devin/dsh-central-baea <isolated-project>` at `2026-11-29T12:32:07.284675Z`; ready `2026-11-29T12:32:09.350551Z`; probes `12:32:09.357–12:32:09.373Z`; shutdown rc `0`.
- No screenshot: this is HTTP/Remote validation, not a pixel surface. Temporary payload/home/project tree was deleted; only small logs/JSON retained.

## Runtime matrix highlights

- `commands/list` HTTP 200 but returned only `export`, `feedback`, `permission`; compact/goal/plan absence is recorded as an adjacent catalog observation.
- `/compact` HTTP 200 and logged command lifecycle, but result was error: `Compaction is unavailable because this process has an active compaction, or the agent is not idle.`. Oracle fresh idle session: success `No compactable history yet.`
- `/export` exact success text passed; `/export anywhere` exact rejection passed.
- blank `/feedback` exact usage error passed.
- `/feedback fleet55 validation feedback` failed as `JS bridge transport error: command invocation failed: session.append is not a function`; zero `feedback/record` events.
- unmatched `/cef55-unmatched-command` correctly returned host `value:null`; client handling remains wrong by exact source.
- Desktop private cookie export: HEAD `401`, GET `401`.
- Ordinary browser cookie after token sign-in: HEAD `500`, GET `500`, body prefix `'session log export failed to read the stored log'`, ZIP valid `False`.

## Fixed since fleet54

`CEF54-01` is fixed: `rust/apps/web/src/backend.rs:5663-5705` registers cancellable `commands/execute`; `rust/apps/dsh/src/desktop_remote.rs:871-889` derives external unary routes from dispatcher inventory; runtime command probes reached execution/admission. The migration contract file still says the endpoint is not composed (`rust/migration/validation/gpui-desktop-backend-contract.md:35,65`), a stale validation-document observation rather than a counted product defect.

## Residual/new defects

See `defects.json` for full reproduction metadata and `pass-fail-matrix.json` for the machine matrix. Compact IDs:

| id | classification | finding |
|---|---|---|
| CEF55-01 | residual | `/compact` false busy/not-idle error on fresh idle session |
| CEF55-02 | residual | nonempty `/feedback` hollow session append failure; no `feedback/record` |
| CEF55-03 | residual | unmatched admission dropped in GPUI; browser copy not oracle exact |
| CEF55-04 | residual | successful `/export` has no `command/executed` download hook |
| CEF55-05 | residual | session menu writes fixed overwritten JSON, not ZIP flow |
| CEF55-06 | residual | desktop owner cookie rejected 401 by export route |
| CEF55-07 | new | ordinary authenticated browser cookie gets 500, no ZIP |
| CEF55-08 | residual | archive transfer/format remains buffered/base64 plus dormant uncompressed v2 native implementation |

## Exact source/oracle anchors

Small exact excerpts are in `excerpts/`; `static-analysis.json` records hashes and grep facts. Key anchors:

- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-98` projects only `id`, `sessionId`, and `session.id` for command agents; `node_worker.rs:6449-6474` passes that object directly to legacy handlers.
- `rust/apps/dsh-gpui/src/main.rs:12129-12150` ignores the boolean admission result; `session.rs:650-670` reduces the remote result to `value.is_some()`.
- Correct unmatched mapper exists at `ui-commands/.../surface.rs:601-623` but is not wired into GPUI.
- `browser_app.rs:4098-4145` uses `Unknown or unavailable slash command`, not `unknown or malformed command: <line>`.
- `main.rs:20297-20323` writes `$HOME/Downloads/dsh-session-log.json` with `std::fs::write`.
- `node_worker.rs:4638-4667,6489-6514` buffers entire Fetch responses with `arrayBuffer`/base64; `archive.rs:246-305` builds one uncompressed in-memory ZIP and `archive.rs:5-8` hard-codes `session.v2.jsonl`.
- Oracle anchors are in `oracle-*.txt`, including `packages/compaction/command-compact/src/index.ts:60-108`, `packages/feedback/command-feedback/src/index.ts:55-128`, `packages/session-query/session-log-export/src/client/index.ts:62-84`, `packages/host/authentication-desktop/src/index.ts:23-42`, and `apps/desktop-host/src/index.ts:150-170`.

All compared embedded TypeScript oracle files were byte-identical to the oracle checkout (`candidate-typescript-oracle-file-comparison.json`), so these are migration/composition defects rather than oracle drift.

## Commands and cleanup

Exact commands and artifact-local scripts are in `commands.log`, `collect_static.py`, `validate_runtime.py`, and `run_when_lock_free.sh`. No product source edit, commit, push, PR, branch switch, cargo build, dependency install, or broad test suite occurred. No binaries, node_modules, payload caches, target dirs, or extraction trees were copied into artifacts.
