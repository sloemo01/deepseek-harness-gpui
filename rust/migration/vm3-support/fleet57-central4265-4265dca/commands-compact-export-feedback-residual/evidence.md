# commands-compact-export-feedback-residual — fleet57 validation evidence

Generated: `2026-11-29T13:55:29.216610Z`  
Candidate: `4265dcaee0524760e053106a80a1dab890e3831f`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/commands-compact-export-feedback-residual`

## Verdict

**fail** — exact fresh-runtime validation at candidate `4265dcae` found **8** compact/export/feedback defects (`defects.json`). Compact oracle pass: `False`; feedback durable pass: `False`.

## Runtime freshness and serialization

- Manifest copy: `build-manifest-copy.json`; verification: `binary-verification.json`, `binary-sha256.txt`.
- Binary built at: `2026-11-29T13:44:49.602918+00:00`; launched at `2026-11-29T13:52:02.387660Z`; ready at `2026-11-29T13:52:19.731024Z`; probe window `2026-11-29T13:52:19.731105Z` through `2026-11-29T13:52:19.750437Z`; shutdown rc `0`.
- `dsh` sha256 `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`, size `60634464`, exact manifest match.
- Runtime source `/Users/devin/dsh-central-baea` was exact commit before launch (`runtime-evidence.jsonl`).
- Lock `/tmp/dsh57-runtime-lock` was acquired for this measurement at `2026-11-29T13:52:02Z` and released at `2026-11-29T13:52:22Z`; exact owner/pid/timestamps are in `lock.log`. Foreign lock owners before and after the measurement were not removed or stolen.
- No screenshot: this is HTTP/Remote validation, not a pixel surface. Temporary payload/home/project tree was deleted; only small logs/JSON retained.

## Runtime matrix highlights

- `commands/list` names: `['export', 'feedback', 'permission']`; complete six-command catalog: `False`.
- `/compact` result: `Compaction is unavailable because this process has an active compaction, or the agent is not idle.`. Oracle fresh idle session: success `No compactable history yet.`
- `/export` exact success text passed: `True`; `/export anywhere` exact rejection passed: `True`.
- blank `/feedback` exact usage error passed: `True`.
- `/feedback fleet57 validation feedback`: result/error `JS bridge transport error: command invocation failed: session.append is not a function`; `feedback/record` observed `False`.
- unmatched `/cef57-unmatched-command` host `value:null`: `True`; client handling remains wrong by exact source.
- Desktop private cookie export: HEAD `401`, GET `401`, ZIP entries `[]`.
- Ordinary browser cookie after token sign-in: HEAD `500`, GET `500`, body prefix `'session log export failed to read the stored log'`, ZIP valid `False`, entries `[]`.


## Fleet56-to-candidate delta reviewed

The immediate fleet56 baseline was treated as evidence to revalidate, not copied. Mechanical exact-object diff over the relevant compact/export/feedback/unmatched/archive files shows changes only in `rust/apps/dsh/src/desktop_remote.rs`, `rust/crates/client/web/src/browser_app.rs`, and `rust/crates/cordis/src/js_bridge/node_worker.rs` (`static-analysis.json`). Those diffs are remote-connection status/pairing, browser context/error/time-zone presentation, and sandbox-policy projection respectively; they do not touch the compact/feedback command-agent projection, unmatched admission, export download hook, menu write, webserver authentication composition, or archive transfer. The compatibility command mirror, native export client/archive, session command boolean reduction, webserver authorization, and desktop authentication composition are unchanged. Runtime evidence above independently re-proved every fleet56 defect at exact candidate `4265dcae`.

## Fixed/residual classification

Fixed since fleet56: `[]`.

Current defects:

| id | classification | finding |
|---|---|---|
| CEF57-01 | residual | /compact still fails oracle fresh-idle behavior |
| CEF57-02 | residual | Nonempty /feedback is not durably appended/acknowledged |
| CEF57-03 | residual | Unmatched command admission is dropped in GPUI and browser fallback copy is not oracle-exact |
| CEF57-04 | residual | Successful /export acknowledgement has no oracle command/executed download hook in GPUI or native browser |
| CEF57-05 | residual | GPUI session-menu download writes a fixed overwritten JSON file rather than the oracle ZIP flow |
| CEF57-06 | residual | Export ZIP route does not serve the desktop owner credential as a valid ZIP |
| CEF57-07 | residual | Ordinary authenticated browser cookie export route does not return a valid ZIP |
| CEF57-08 | residual | Archive implementation/transfer remains non-oracle-equivalent: whole-body buffering/base64 and dormant uncompressed v2-only native ZIP |

## Exact source/oracle anchors

Small exact excerpts are in `excerpts/`; `static-analysis.json` records hashes and grep facts. Key candidate anchors:

- `rust/apps/web/src/backend.rs:1873-1918,2898-2948,5682-5724` command agent/execution registration.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-98` hollow JSON command-agent projection with no `runMaintenance` or callable `session.append`; `rust/crates/cordis/src/js_bridge/node_worker.rs:6483-6505` direct legacy handler invocation.
- `rust/apps/dsh-gpui/src/main.rs:12134-12155` drops boolean command admission; `rust/crates/api/session-controller/src/units/u003/session.rs:650-670` reduces remote result to `value.is_some()`.
- Correct unmatched mapper exists at `rust/crates/client/ui-commands/src/units/u144b/surface.rs:601-623` but is not wired into GPUI; browser hardcodes non-oracle copy at `rust/crates/client/web/src/browser_app.rs:4134-4182`.
- `rust/apps/dsh-gpui/src/main.rs:20343-20370` writes `$HOME/Downloads/dsh-session-log.json` with `std::fs::write`.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:4662-4676,6523-6547,7059-7066` buffers entire Fetch responses with `arrayBuffer`/base64; `rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:5-8,246-305` builds one uncompressed in-memory ZIP and hard-codes `session.v2.jsonl`.
- Oracle anchors: `packages/compaction/command-compact/src/index.ts:60-108`, `packages/compaction/compaction-basic/src/index.ts:425-473`, `packages/feedback/command-feedback/src/index.ts:55-128`, `packages/client/ui-commands/src/client/service.ts:420-478`, `packages/session-query/session-log-export/src/client/index.ts:62-84`, `packages/session-query/session-log-export/src/index.ts:173-234`, `packages/session-query/session-log-export/src/archive.ts:347-425,496-673`, `apps/desktop-host/src/index.ts:150-170`, `packages/host/authentication-desktop/src/index.ts:23-42`.

All compared embedded TypeScript oracle files were byte-identical to the oracle checkout (`candidate-typescript-oracle-file-comparison.json`), so these are migration/composition defects rather than oracle drift.

## Commands and cleanup

Exact scripts/commands are in `commands.log`, `collect_static.py`, `validate_runtime.py`, `run_when_lock_free.py`, and `finalize.py`. No product source edit, commit, push, PR, branch switch, cargo build, dependency install, or broad test suite occurred. No binaries, node_modules, payload caches, target dirs, or extraction trees were copied into artifacts.
