# fleet52 lane evidence: compact/export/feedback, unmatched admission, export download/archive

Lane: `commands-compact-export-feedback-residual`  
Candidate under test: `c9ff5b7565c004d124b2c523119c712b01256938`  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 8 residual defects; no relevant fleet45 defect is fixed, none became stale, and no additional distinct defect was needed beyond the eight mechanism-level residuals below.**

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet52-runtime/build-manifest.json` (`build-manifest-copy.json`).
- Manifest candidate: `c9ff5b7565c004d124b2c523119c712b01256938`; built at `2026-11-29T09:59:45.796335+00:00`.
- Runtime source worktree `/Users/devin/dsh-central-baea` was exactly that commit before launch.
- Binary: `/tmp/dshcentralrel-target/release/dsh`; sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, size 58,411,904. The harness refused stale binaries and verified the hash before launch.
- Runtime lock: `run_when_lock_free.sh` waited for atomic `mkdir /tmp/dsh52-runtime-lock`, wrote owner/pid/acquired_at inside it, held it through launch/measurement/shutdown, and released it afterward. See `lock.log`.
- Lock acquired/validation launch: `2026-11-29T10:16:09.877505Z`; host ready: `2026-11-29T10:16:24.317082Z`; measurement finished: `2026-11-29T10:16:24.450303Z`; child return code 0.
- Browser handoff was suppressed with a validation-only nonempty `SSH_CONNECTION`; the printed process-local token in `host.stdout.log` was redacted before copying. The minted cookie was never written.
- No GUI process was driven; this lane's oracle surface is the same unary HTTP backend and web route consumed by GPUI. `screenshots/` is intentionally empty.
- Temporary lane-private home/project/workspace was deleted by the harness; no payload caches, binaries, `.tmp` trees, target dirs, or large runtime state were copied.

## Runtime observations

1. `session/create` succeeded with HTTP 200 (`session-create-response.json`).
2. Six GPUI-shaped `commands/execute` requests all returned **HTTP 404 `not found`**:
   - `/compact` — `cef52-compact-bare-response.json`
   - `/export` — `cef52-export-bare-response.json`
   - `/export` with a path argument — `cef52-export-args-response.json`
   - blank `/feedback` — `cef52-feedback-empty-response.json`
   - text `/feedback` — `cef52-feedback-text-response.json`
   - unmatched `/definitely-not-a-real-command` — `cef52-unmatched-response.json`
3. No durable command or feedback events were observed: `runtime-command-analysis.json` has empty `event_kinds`, `command_run_events`, `command_done_events`, `durable_feedback_kinds`, and `feedback_events`.
4. Private desktop-cookie export route probe: both HEAD and GET `/api/session.export?sessionId=<session>&includeDescendants=true` returned **HTTP 401 Unauthorized** (`export-route-observation.json`).
5. Independent browser-auth probe: the process-local startup token minted a normal web auth cookie (HTTP 303, one `Set-Cookie`; secret redacted). With that cookie, both HEAD and GET export returned **HTTP 500**. GET body prefix was exactly `session log export failed to read the stored log`; no ZIP magic, valid zip, or entries (`authenticated-export-archive-observation.json`).
6. `host.stderr.log` line 361 independently shows the same methodless native-service projection failure during legacy workspace activation: `this.ctx.sessionPersistence.list is not a function`.

## Static exact-candidate/oracle comparison

Static inspection used `git show c9ff5b7565c004d124b2c523119c712b01256938:<path>`, not the mutable parent checkout. Small excerpts are in `excerpts/`; file-level mechanical hashes relative to fleet51 are in `candidate-fleet51-file-comparisons.json`.

- `rust/migration/validation/gpui-desktop-backend-contract.md:65` explicitly records `commands/execute` as shell-consumed but **not composed** (`GPUI-BC-004`). Runtime independently confirms 404.
- Oracle `packages/interaction/commands/src/index.ts:263,314,360-366` declares `CommandRuntime` a `TypertRemoteService` with remote `list` and `execute`; oracle `packages/api/remotes/src/client/index.ts:208` mounts `commandsRemote`.
- Oracle `/compact`: `packages/compaction/command-compact/src/index.ts:68-73` calls compaction with the real invocation agent and returns exact fresh-session text `No compactable history yet.`
- Candidate hybrid mirror `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:72-98` constructs only `{id, sessionId, session:{id}}` before dispatching the legacy callback. That is not the oracle full `Agent`/append-capable `Session` object.
- Oracle `/feedback`: `packages/feedback/command-feedback/src/index.ts:59-64,74-82` appends durable `feedback/record` and acknowledges with the real anonymous user id. The hollow mirror cannot provide the required append-capable session.
- Oracle unmatched admission: `packages/client/ui-commands/src/client/service.ts:425-428` maps an undefined execution result to `unknown or malformed command: <line>`.
- Candidate GPUI `rust/apps/dsh-gpui/src/main.rs:12295-12314` only handles `Err` from `session.command(...)` and discards the successful bool. `rust/crates/api/session-controller/src/units/u003/session.rs:652-669` maps missing execution to `false`. The correct mapper exists in `rust/crates/client/ui-commands/src/units/u144b/surface.rs:607-616` but is not used by production GPUI.
- Oracle export command/client: `packages/session-query/session-log-export/src/index.ts:80-94` registers `/export` and authenticated GET/HEAD `/api/session.export`; `packages/session-query/session-log-export/src/client/index.ts:82-84` listens for successful `command/executed` and invokes `controller.download(sessionId)`; `controller.ts:113-126` HEADs then saves the oracle ZIP filename.
- Exact-candidate `rust/apps/dsh-gpui` has zero `command/executed` or `session.export` integration (recorded in `static-analysis.json`).
- Candidate menu `rust/apps/dsh-gpui/src/main.rs:20355-20364` writes pretty JSON to fixed `$HOME/Downloads/dsh-session-log.json`, silently overwriting and never invoking the export controller/route/ZIP filename flow.
- Oracle archive `packages/session-query/session-log-export/src/archive.ts:347-415` incrementally yields root log, descendant logs, attachments, and missing reports; the oracle bounded-memory constants are explicit at `archive.ts:496-502`, `streamSessionLogZip` streams at `archive.ts:635-698`, and `index.ts:218-228` serves that stream as `application/zip`.
- Candidate worker projection `rust/crates/cordis/src/js_bridge/node_worker.rs:4795-4845` installs selected service projections but no faithful `sessionPersistence`, `sessionQuery`, `attachments`, or live `sessions` projection for export; lines 4890-4900 explicitly say named-but-unprojected services fall back to methodless transport data or `{}`. This mechanically explains the exact oracle 500 copy at oracle `packages/session-query/session-log-export/src/index.ts:187-213`.
- Candidate bridge `rust/crates/cordis/src/js_bridge/node_worker.rs:4333-4338` buffers route response bytes with `response.arrayBuffer()` before ending the response, and lines 6111-6115 likewise buffer an entire response body to base64 for bridge transport.
- Candidate native archive implementation `rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:6-8,246-250` hard-codes v2 names/constants and writes an in-memory uncompressed ZIP; it is not oracle-equivalent bounded streaming behavior. The active runtime path is the hybrid legacy route, which currently fails earlier with HTTP 500.
- Candidate web route auth projection `rust/crates/host/webserver/src/units/u007c/js_mirror.rs:60-66` correctly treats omitted auth as required. However `rust/apps/dsh/src/desktop.rs:166-167` wires the private desktop secret only into the unary RPC `DesktopAdmission`; exact-candidate grep found no production composition of `host-authentication-desktop` in the desktop boot/app composition. Runtime confirms the private cookie is rejected.

## Defect matrix and fleet45/fleet51 overlap classification

| ID | Defect | Candidate evidence | Fleet45 overlap |
|---|---|---|---|
| CEF52-01 | `commands/execute` is not composed; all command submissions 404 | Runtime six cases; contract line 65 | **residual** |
| CEF52-02 | `/compact` mirror receives hollow agent, not oracle full Agent | `js_mirror.rs:72-98` | **residual-changed** (still residual; mechanism now the hybrid hollow mirror, latent behind CEF52-01) |
| CEF52-03 | `/feedback` cannot append oracle durable `feedback/record` through hollow session | `js_mirror.rs:72-98`; no runtime events | **residual-changed** (still residual; mechanism now the hybrid hollow mirror, latent behind CEF52-01) |
| CEF52-04 | GPUI drops unmatched `Ok(false)` rather than surfacing unknown/malformed admission | `main.rs:12295-12314`; `session.rs:652-669` | **residual** (currently unreachable because endpoint is absent) |
| CEF52-05 | GPUI lacks `/export` command-success download hook | zero `command/executed`/`session.export` matches in GPUI | **residual** |
| CEF52-06 | Menu writes fixed overwritten JSON rather than oracle ZIP flow | `main.rs:20355-20364` | **residual** |
| CEF52-07 | Authenticated export archive fails 500; response path buffers rather than bounded streams | token-cookie GET/HEAD 500; methodless service projection; `node_worker.rs:4333-4338,6111-6115` | **residual-changed** (active hybrid route rather than inactive native port) |
| CEF52-08 | Private desktop cookie cannot authorize export route | private-cookie GET/HEAD 401 | **residual** |

`defects.json` contains detailed reproduction steps, oracle references, candidate references, and impact for each row. `pass-fail-matrix.json` is the machine-readable criterion matrix.

## Bottom line

The direct central Rust/GPUI candidate still cannot execute compact/export/feedback or unmatched command input through the production GPUI backend at all: the endpoint is absent and returns 404. The export web route is present enough to distinguish auth layers, but the private desktop credential is rejected (401), and a valid browser-auth cookie reaches archive generation only to fail with HTTP 500 instead of producing a ZIP. GPUI also still lacks the oracle download hook and uses a fixed JSON overwrite menu action. These are residual defects at exact candidate `c9ff5b7565c004d124b2c523119c712b01256938`, not stale fleet45 copies.
