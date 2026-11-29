# commands-compact-export-feedback-residual — fleet54 validation evidence

Generated: `2026-11-29T11:55Z`  
Lane: `commands-compact-export-feedback-residual`  
Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/commands-compact-export-feedback-residual`

## Verdict

**Validation status: blocked for runtime, with static candidate failure evidence.**

The exact candidate still has **8 compact/export/feedback defects** (`defects.json`). The most important one is not inferential: the candidate's own migration contract states that `commands/execute` is consumed by the shell but **not composed** (GPUI-BC-004). Exact-candidate route construction derives external unary routes from dispatcher inventory, and the pinned inventory contains `commands/list` but not `commands/execute`. Therefore the oracle compact/export/feedback admission path cannot be satisfied.

Runtime HTTP probes were **not performed**. The mandatory mkdir lock `/tmp/dsh54-runtime-lock` was continuously owned by lane `bash-jobs-lifecycle-residual` (`pid=29721`, acquired `2026-11-29T11:42:15Z`). At observation time its owner process remained alive with a child `sleep 3600` even after its own artifacts recorded `gpui killed: 2026-11-29T11:49:07Z`. This lane did not steal the lock and launched no `dsh`, `dsh-gpui`, or app process. Details: `runtime-blocked.json`.

## Runtime freshness evidence

The shared manifest was inspected before waiting:

- manifest: `build-manifest-copy.json` copied from `/Users/devin/dsh-fleet54-runtime/build-manifest.json`
- manifest candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- built at: `2026-11-29T11:33:17.537254+00:00`
- `dsh` sha256: `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`, size `59126688`
- `dsh-gpui` sha256: `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`, size `59442784`
- local verification record: `binary-verification.json`, `binary-sha256.txt`

Because no runtime measurement was performed, `result.json` leaves `binary_built_at` empty per the static-only/blocked reporting rule.

## Mechanical oracle comparison

`candidate-typescript-oracle-file-comparison.json` records byte comparisons of oracle TypeScript files embedded in the candidate against the oracle checkout; the compared oracle files were byte-identical. Thus differences below are migration/composition differences, not oracle drift.

Important oracle anchors:

- `packages/interaction/commands/src/index.ts:333-430` — `execute` resolves scoped commands, emits `command/run` / `command/done`, and returns `undefined` for syntax/name misses.
- `packages/client/ui-commands/src/client/service.ts:420-478` — remote `commands/execute` transport and exact unmatched copy `unknown or malformed command: <line>`.
- `packages/compaction/command-compact/src/index.ts:60-108` — `/compact` invokes `ctx.compaction.compactNow(invocation.agent, ...)`; fresh no-history success includes `No compactable history yet.`
- `packages/feedback/command-feedback/src/index.ts:55-128` — blank `/feedback` reports `Feedback text is required. Usage: /feedback <text>`; nonempty feedback appends durable `feedback/record`.
- `packages/session-query/session-log-export/src/index.ts:70-101` — `/export` success text `Session log download requested.`; path arguments rejected.
- `packages/session-query/session-log-export/src/client/index.ts:82-84` — successful `command/executed` invokes `controller.download(sessionId)`.
- `packages/session-query/session-log-export/src/archive.ts:1-24,327-353,496-673` — streamed compressed ZIP, bounded chunks/backpressure, descendants/attachments.
- `apps/desktop-host/src/index.ts:150-170` plus `packages/host/authentication-desktop/src/index.ts` — desktop-private `dsh-desktop-session` verifier composition.

## Defect matrix

See `pass-fail-matrix.json` for machine-readable rows and `defects.json` for complete reproduction/impact metadata.

| id | classification | severity | finding |
|---|---:|---:|---|
| CEF54-01 | residual | critical | `commands/execute` is not composed; candidate documentation explicitly calls this residual gap GPUI-BC-004. |
| CEF54-02 | residual | critical | `/compact` cannot execute through the oracle path; mirrored legacy command agents are hollow even apart from transport absence. |
| CEF54-03 | residual | critical | `/feedback` cannot durably append `feedback/record` through the oracle path. |
| CEF54-04 | residual | major | unmatched command admission is dropped in GPUI and browser fallback copy is not oracle-exact. |
| CEF54-05 | residual | critical | no successful `/export` `command/executed` download hook exists in the candidate GPUI/native-browser path. |
| CEF54-06 | residual | major | GPUI session menu writes fixed overwritten `$HOME/Downloads/dsh-session-log.json`, not a per-session ZIP download. |
| CEF54-07 | residual | major | archive transfer is whole-body buffered/base64 in the compatibility bridge; native ZIP generation is whole-archive in-memory and uncompressed, unlike bounded streamed DEFLATE. |
| CEF54-08 | residual | critical | desktop authentication provider exists but is not composed in production; named webserver routes bypass RPC admission. |

## Exact candidate evidence highlights

1. `rust/migration/validation/gpui-desktop-backend-contract.md:34-35` says `commands/list` is composed but `commands/execute` is **not composed**, residual gap GPUI-BC-004; line 65 repeats this in the gap table.
2. `rust/apps/web/src/backend.rs:5423-5436` composes `commands/list` scoped by `agentId`; no production `commands/execute` registration was found in inspected backend/router files.
3. `rust/apps/dsh/src/desktop_remote.rs:822-842` registers externally only endpoints present in dispatcher inventory; `rust/apps/dsh/src/desktop_remote.rs:2544-2584` pins `commands/list` but not `commands/execute`.
4. `rust/apps/dsh-gpui/src/remote.rs:349-390` still posts `commands/execute`, so the shell expects the missing endpoint.
5. `rust/crates/api/session-controller/src/units/u003/session.rs:650-670` reduces the remote result to `value.is_some()`.
6. `rust/apps/dsh-gpui/src/main.rs:12178-12199` ignores that successful boolean/result entirely; only transport errors are surfaced. The correct unmatched mapper exists at `rust/crates/client/ui-commands/src/units/u144b/surface.rs:601-623` but is not wired into this path.
7. `rust/crates/client/web/src/browser_app.rs:4084-4131` uses `Unknown or unavailable slash command`, not oracle exact `unknown or malformed command: <line>`.
8. `rust/apps/dsh-gpui/src/main.rs:20354-20367` writes pretty JSON to `$HOME/Downloads/dsh-session-log.json` with no session id in the filename.
9. `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-89` intentionally projects only `{id, sessionId, session:{id}}` for command agents; `rust/crates/cordis/src/js_bridge/node_worker.rs:6463-6470` passes that hollow object directly to legacy handlers.
10. `rust/crates/cordis/src/js_bridge/node_worker.rs:4663` and `6503-6513` buffer complete response bodies with `arrayBuffer()`/base64; `rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:246-305` also builds a complete uncompressed ZIP `Vec<u8>`.
11. `rust/apps/dsh/src/desktop.rs:167-168` constructs `DesktopAdmission` for RPC; `rust/crates/host/src/rpc.rs:182-212` dispatches named webserver routes before RPC admission. The native provider helper at `rust/crates/host/authentication-desktop/src/units/u007a/plugin.rs:192-203` has no production composition found by exact-candidate grep.

Small exact excerpts are in `excerpts/`; no binaries, payload caches, node_modules, target directories, or large runtime state were copied.

## Runtime probe script prepared but not executed

`validate_runtime.py` is present for audit. It would have launched the exact manifest binary against `/Users/devin/dsh-central-baea`, created an isolated project/home, passed the desktop secret over fd 3, probed:

- `commands/list`
- `commands/execute` for `/compact`, `/export`, `/export anywhere`, blank `/feedback`, nonempty `/feedback`, and unmatched `/cef54-unmatched-command`
- `session/events` for `command/run`, `command/done`, and `feedback/record`
- HEAD/GET `/api/session.export`
- ordinary browser-cookie and desktop-private-cookie variants

The script was updated before the wait with a lane-private payload-manifest correction using symlinks to the shared backing store because other lanes observed a stale cross-lane legacy payload path. Since the host never launched, that workaround was never used and no payload/temp tree was created by this lane. `run_when_lock_free.sh` and `runner.nohup.log` document the serialized waiter.

## Commands performed

Exact commands are in `commands.log`. Runtime-blockage observations used only `ls`, `cat`, `ps`, `pgrep`, `date`, `git show`, `git grep`, hash verification, and local Python file writers. No cargo build, dependency install, broad test suite, branch switch, product source edit, commit, push, or PR was performed.

## Classification against fleet53

All eight findings correspond to the fleet53 compact/export/feedback defect cluster and remain **residual** at exact candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` by static evidence. Fleet53's exact runtime status codes were not copied as current proof. Archive HTTP status/ZIP-byte behavior remains runtime-unverified in this lane because the mandatory lock did not become available; the architectural streaming mismatch is nevertheless source-proven.
