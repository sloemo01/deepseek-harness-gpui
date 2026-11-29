# fleet60 commands/compact/export/feedback residual validation

- Lane: `commands-compact-export-feedback-residual`
- Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- Prior complete baseline: fleet58 `725e33f29b3c3e336fa9aade145c7de68d95701b`
- Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Verdict: **fail** — 8 defects; 10 evidence checks pass and 8 product/oracle checks fail.
- Binary: `/Users/devin/dsh-fleet60-runtime/dsh`, sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, manifest built at `2026-11-29T15:20:18.665153+00:00`, exact candidate match `True`.
- Runtime: launched `2026-11-29T15:28:53.474782Z`, ready `2026-11-29T15:29:13.860841Z`, shutdown rc `0`; lock evidence in `lock.log`. No GUI screenshot was needed because validation is Remote/HTTP behavior; screenshot_time=null.

## Runtime facts

- `/compact` fresh session returned error `Compaction is unavailable because this process has an active compaction, or the agent is not idle.`; oracle expects success `No compactable history yet.` (`packages/compaction/command-compact/src/index.ts:67-74`).
- `/export` bare and argument error copies exactly match oracle; `/feedback` empty usage error exactly matches oracle.
- Nonempty `/feedback` failed transport: `JS bridge transport error: command invocation failed: session.append is not a function`; durable feedback events observed: `[]`.
- Unmatched host admission returned `value=null` (correct admission signal), but client surfacing remains defective by exact static comparison.
- Desktop private-cookie export route: HEAD `401`, GET `401`, ZIP entries `[]`.
- Ordinary authenticated browser cookie export route: HEAD `500`, GET `500`, GET prefix `session log export failed to read the stored log`, ZIP valid `False`.

## Oracle comparison

- The candidate copies of the oracle TypeScript files for commands, compaction, feedback, export client/controller/archive, desktop host, and desktop authentication are byte-identical to the oracle checkout (`candidate-typescript-oracle-file-comparison.json`). This makes the Rust/GPUI behavioral deltas mechanically attributable rather than oracle drift.
- Key oracle requirements: compact fresh idle success at `packages/compaction/command-compact/src/index.ts:67-74`; feedback durable append at `packages/feedback/command-feedback/src/index.ts:59-82`; unmatched exact notice at `packages/client/ui-commands/src/client/service.ts:425-428` and detached admission fallback at `:468-477`; export command hook at `packages/session-query/session-log-export/src/client/index.ts:82-84`; HEAD then browser save at `packages/session-query/session-log-export/src/client/controller.ts:113-126`; streaming archive behavior at `packages/session-query/session-log-export/src/archive.ts:347-425,496-673`; desktop authentication composition at `apps/desktop-host/src/index.ts:159-166`.

## fleet58 delta

- `static-analysis.json` reports all defect-owning regions byte-identical since fleet58: `True`. Relevant files that did change were unrelated test/workspace/model/terminal regions; no lane defect is fixed or behaviorally changed at d6e23593. Runtime outcomes were independently reproved rather than copied.

## Defects

### CEF60-01 — /compact fails oracle fresh-idle behavior (critical, residual)
- fleet45 overlap: CEF-01 residual; fleet58 overlap: CEF58-01 residual; changed since fleet58: False.
- Candidate refs: rust/apps/web/src/backend.rs:1876-1922, rust/apps/web/src/backend.rs:2952-2996, rust/apps/web/src/backend.rs:5809-5851, rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-98, rust/crates/cordis/src/js_bridge/node_worker.rs:6623-6649.
- Oracle refs: packages/compaction/command-compact/src/index.ts:59-108, packages/compaction/compaction-basic/src/index.ts:425-477.
- Reproduction/evidence: Launch the exact dsh desktop-host binary with the fd-3 private control channel, create a fresh standard session, and POST commands/execute with line `/compact`. At d6e23593 it returned kind=error text `Compaction is unavailable because this process has an active compaction, or the agent is not idle.`; the oracle fresh-idle result is success `No compactable history yet.` The mirrored JavaScript invocation.agent remains an id-only object, while oracle compactNow calls agent.runMaintenance and uses agent.session.
- Evidence files: cef60-compact-bare-response.json, runtime-command-analysis.json, cef60-session-events-response.json, excerpts/candidate-region-backend-live-command-agent.txt, excerpts/candidate-js-mirror-agent.txt, excerpts/oracle-compact.txt, excerpts/oracle-compaction-basic-maintenance-busy.txt.
### CEF60-02 — Nonempty /feedback is not durably appended or acknowledged (critical, residual)
- fleet45 overlap: CEF-02 residual; fleet58 overlap: CEF58-02 residual; changed since fleet58: False.
- Candidate refs: rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-98, rust/crates/cordis/src/js_bridge/node_worker.rs:6623-6649.
- Oracle refs: packages/feedback/command-feedback/src/index.ts:52-128.
- Reproduction/evidence: POST `/feedback fleet60 validation feedback` to a live fresh session. Candidate returns commands/execute-failed: `JS bridge transport error: command invocation failed: session.append is not a function`; session/events contains command/run and command/done but zero feedback/record events. Oracle recordFeedback calls session.append(`feedback/record`, ...) before returning the success acknowledgement.
- Evidence files: cef60-feedback-text-response.json, cef60-session-events-response.json, runtime-command-analysis.json, excerpts/candidate-js-mirror-agent.txt, excerpts/oracle-feedback.txt.
### CEF60-03 — Unmatched command admission is dropped in GPUI and browser fallback copy is not oracle-exact (major, residual)
- fleet45 overlap: CEF-03 residual; fleet58 overlap: CEF58-03 residual; changed since fleet58: False.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:12208-12230, rust/crates/api/session-controller/src/units/u003/session.rs:650-670, rust/crates/client/ui-commands/src/units/u144b/surface.rs:607-624, rust/crates/client/web/src/browser_app.rs:4150-4199.
- Oracle refs: packages/client/ui-commands/src/client/service.ts:420-478.
- Reproduction/evidence: POST unknown line `/cef60-unmatched-command`. Host admission correctly returns value=null, but Session.command maps the Remote value to `value.is_some()` and GPUI ignores the boolean after clearing the draft, so no oracle `unknown or malformed command: <line>` notice appears. Browser hardcodes `Unknown or unavailable slash command`, which omits the oracle prefix and offending line.
- Evidence files: cef60-unmatched-response.json, runtime-command-analysis.json, excerpts/candidate-region-gpui-execute-command-line.txt, excerpts/candidate-region-browser-execute-slash-command.txt, excerpts/candidate-session-command-bool.txt, excerpts/oracle-client-commands-execute.txt.
### CEF60-04 — Successful /export acknowledgement has no oracle command/executed download hook in GPUI or native browser (critical, residual)
- fleet45 overlap: CEF-04 residual; fleet58 overlap: CEF58-04 residual; changed since fleet58: False.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:12208-12230, rust/crates/session-query/session-log-export/src/units/u030b/client.rs:73-122, rust/crates/client/web/src/browser_app.rs:4150-4199.
- Oracle refs: packages/client/ui-commands/src/client/service.ts:420-478, packages/session-query/session-log-export/src/client/index.ts:82-84, packages/session-query/session-log-export/src/client/controller.ts:35-49,113-130.
- Reproduction/evidence: POST `/export`; host admission succeeds with exact copy `Session log download requested.`, but exact grep evidence finds no `command/executed` in the GPUI/native browser/export-controller production files and the native controller has copy state but no download method. Oracle emits command/executed for admitted commands and downloads when commandName is export and result.kind is success.
- Evidence files: cef60-export-bare-response.json, static-grep-evidence.txt, static-analysis.json, excerpts/candidate-export-client.txt, excerpts/oracle-export-client-hook.txt, excerpts/oracle-export-controller-download.txt.
### CEF60-05 — GPUI session-menu download writes a fixed overwritten JSON file rather than the oracle ZIP flow (major, residual)
- fleet45 overlap: CEF-05 residual; fleet58 overlap: CEF58-05 residual; changed since fleet58: False.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:20606-20620.
- Oracle refs: packages/session-query/session-log-export/src/client/controller.ts:35-49,113-130, packages/session-query/session-log-export/src/index.ts:89-103.
- Reproduction/evidence: Open the GPUI session menu and choose Download session log. Candidate serializes the in-memory snapshot as pretty JSON and writes it to `$HOME/Downloads/dsh-session-log.json` (or fixed relative fallback), ignoring write failure. It does not HEAD `/api/session.export?sessionId=<id>&includeDescendants=true`, does not use a session-specific `.zip` filename, and repeated exports overwrite the same JSON file.
- Evidence files: excerpts/candidate-region-gpui-session-menu-download.txt, static-analysis.json, excerpts/candidate-region-gpui-session-menu-download.txt, excerpts/oracle-export-controller-head.txt.
### CEF60-06 — Export ZIP route does not serve the desktop owner credential as a valid ZIP (critical, residual)
- fleet45 overlap: CEF-07 residual; fleet58 overlap: CEF58-06 residual; changed since fleet58: False.
- Candidate refs: rust/apps/dsh/src/desktop.rs:151-176, rust/apps/dsh/src/desktop.rs:281-341, rust/crates/host/webserver/src/units/u007c/server.rs:1108-1265, rust/crates/host/authentication-desktop/src/units/u007a/plugin.rs:94-149.
- Oracle refs: apps/desktop-host/src/index.ts:153-168, packages/host/authentication-desktop/src/index.ts:23-42.
- Reproduction/evidence: Use the same canonical dsh-desktop-session cookie that authorizes unary RPCs. Session creation and command execution succeed, but HEAD/GET `/api/session.export?sessionId=<live>&includeDescendants=true` return 401/401 with no ZIP entries. Oracle desktop-host activates DesktopAuthentication and authenticates the startup credential through connection.authentication before serving web routes as owner.
- Evidence files: export-route-observation.json, runtime-summary.json, static-grep-evidence.txt, excerpts/candidate-desktop-composition-auth.txt, excerpts/candidate-desktop-webserver-attach.txt, excerpts/oracle-desktop-auth-compose.txt, excerpts/oracle-desktop-auth-provider.txt.
### CEF60-07 — Ordinary authenticated browser cookie export route does not return a valid ZIP (critical, residual)
- fleet45 overlap: not directly runtime-proven in fleet45; residual since fleet58; fleet58 overlap: CEF58-07 residual; changed since fleet58: False.
- Candidate refs: rust/crates/cordis/src/js_bridge/node_worker.rs:4718-4733, rust/crates/cordis/src/js_bridge/node_worker.rs:6663-6687, rust/crates/cordis/src/js_bridge/node_worker.rs:7141-7206.
- Oracle refs: packages/session-query/session-log-export/src/index.ts:89-103, packages/session-query/session-log-export/src/archive.ts:80-91,347-425.
- Reproduction/evidence: Mint the ordinary signed web owner cookie through the printed token sign-in (303 plus one auth cookie), then HEAD/GET the export URL for the live session. Candidate returned 500/500; GET body prefix is `session log export failed to read the stored log`, zip_magic=false, zip_valid=false, zip_entries=[]. Oracle flushes the live session, reads the stored log, and returns a ZIP response for the owner.
- Evidence files: authenticated-export-archive-observation.json, excerpts/candidate-worker-fetch-route-buffering.txt, excerpts/candidate-worker-command-route-buffering.txt, excerpts/oracle-export-command-route.txt, excerpts/oracle-archive-streaming.txt.
### CEF60-08 — Archive implementation/transfer is not oracle-equivalent: whole-body buffering/base64 and an in-memory uncompressed v2-only native ZIP (major, residual)
- fleet45 overlap: CEF-06 residual; fleet58 overlap: CEF58-08 residual; changed since fleet58: False.
- Candidate refs: rust/crates/cordis/src/js_bridge/node_worker.rs:4718-4733, rust/crates/cordis/src/js_bridge/node_worker.rs:6663-6687, rust/crates/cordis/src/js_bridge/node_worker.rs:7141-7206, rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:5-15, rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:246-324, rust/crates/session-query/session-log-export/src/units/u030b/routes.rs:26-55.
- Oracle refs: packages/session-query/session-log-export/src/archive.ts:94-103, packages/session-query/session-log-export/src/archive.ts:347-425, packages/session-query/session-log-export/src/archive.ts:496-673.
- Reproduction/evidence: Inspect the compatibility bridge and native archive at the exact commit. Fetch route responses are fully arrayBuffered before res.end; Fetch Responses are fully arrayBuffered and base64-crossed; synthetic node responses concatenate all chunks then base64-cross them. Native write_zip returns one complete uncompressed Vec and hard-codes session.v2.jsonl. Exact git grep shows zip_route_response/session_log_zip_entries only at their definitions, so the native ZIP path is dormant. Oracle derives the current generation filename, streams bounded DEFLATE chunks with pull backpressure, includes descendants/attachments, and records missing attachments.
- Evidence files: authenticated-export-archive-observation.json, static-grep-evidence.txt, excerpts/candidate-archive-all.txt, excerpts/candidate-worker-fetch-route-buffering.txt, excerpts/candidate-worker-response-buffer-write.txt, excerpts/oracle-archive-streaming.txt.

## Pass/fail matrix

- **PASS** binary manifest exact candidate, sha256, size, and mtime (`binary-verification.json`)
- **PASS** runtime lock serialized under /tmp/dsh60-runtime-lock with owner/pid and release (`lock.log`)
- **PASS** desktop host launches and becomes ready (`runtime-summary.json`)
- **PASS** session/create succeeds with private desktop cookie (`session-create-response.json`)
- **PASS** /export bare acknowledgement exact oracle copy (`cef60-export-bare-response.json`)
- **PASS** /export with arguments exact oracle error copy (`cef60-export-args-response.json`)
- **PASS** /feedback empty exact oracle usage error (`cef60-feedback-empty-response.json`)
- **PASS** host unmatched admission returns null/no command execution (`cef60-unmatched-response.json`)
- **FAIL** /compact fresh idle session oracle result — CEF60-01 (`cef60-compact-bare-response.json`)
- **FAIL** /feedback nonempty durable feedback/record and acknowledgement — CEF60-02 (`cef60-feedback-text-response.json`)
- **FAIL** GPUI/browser unmatched notice oracle-exact — CEF60-03 (`static-analysis.json`)
- **FAIL** successful /export triggers browser/GPUI download hook — CEF60-04 (`static-grep-evidence.txt`)
- **FAIL** GPUI menu download uses session ZIP route and unique zip filename — CEF60-05 (`excerpts/candidate-region-gpui-session-menu-download.txt`)
- **FAIL** desktop private cookie HEAD/GET export route returns valid ZIP — CEF60-06 (`export-route-observation.json`)
- **FAIL** ordinary authenticated browser cookie HEAD/GET export route returns valid ZIP — CEF60-07 (`authenticated-export-archive-observation.json`)
- **FAIL** archive implementation streaming/compression/attachments oracle-equivalent — CEF60-08 (`static-analysis.json`)
- **PASS** candidate TypeScript oracle files byte-identical to oracle checkout (`candidate-typescript-oracle-file-comparison.json`)
- **PASS** defect-owning regions byte-identical since fleet58 baseline (`static-analysis.json`)

## Exact commands and cleanup

See `commands.log`. Static inspection used only `git show <exact-commit>:path` against the parent repository object database; runtime used only the manifest-described fresh binary after sha256 verification. The isolated temporary home/project/workspace was deleted by the validator. No product source was edited, committed, pushed, or switched.
