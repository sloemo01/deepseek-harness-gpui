# fleet50 commands/compact/export/feedback residual validation

Lane: `commands-compact-export-feedback-residual`  
Candidate: `2af33fae601a4cfcadca2582fa313f4737286564`  
Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`/Users/devin/repos/deepseek-harness`)  
Generated: 2026-11-29T08:49Z

## Runtime freshness / serialization

Runtime validation is **blocked**, not silently skipped:

- `/Users/devin/dsh-fleet50-runtime` was absent at 2026-11-29T08:44:14Z, 08:47:30Z, and 08:48:50Z; therefore `/Users/devin/dsh-fleet50-runtime/build-manifest.json` was also absent.
- No old fleet45/46/47/48 binary was used.
- No `dsh`, `dsh-gui`, GPUI, or app process was launched; `/tmp/dsh50-runtime-lock` was never acquired.
- `binary_built_at`, launch time, measurement time, and screenshot time are therefore empty/null in `runtime-blocked.json` and `result.json`.

All conclusions below are exact-candidate static validation. They are not copied from fleet45: the direct `rust/apps/web/src/command_handlers.rs` implementation that produced fleet45 runtime results has been deleted at this candidate, and the command plane has materially changed.

## Method

Candidate facts use read-only `git show` / `git grep` at exact commit `2af33fae601a4cfcadca2582fa313f4737286564`; exact commands are in `commands.log`. Small numbered excerpts are under `excerpts/` with hashes in `excerpts-sha256.txt`. Oracle facts use the TypeScript oracle checkout at commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Central finding

The candidate now has a split-brain command plane:

1. `rust/apps/web/src/backend.rs:2219-2223` declares a backend-owned command registry; `:2544` constructs it with `CommandRuntime::new()`, and `:5063-5070` serves `commands/list` from exactly that registry.
2. `rust/crates/boot/app-boot/src/units/u093a/factories.rs:982-1014` constructs a **different** boot-profile `CommandRuntime`, provides it as the Cordis `commands` service, and mirrors legacy JS command registrations into that separate registry.
3. `rust/apps/dsh/src/desktop_remote.rs:748-823` installs only the dispatcher inventory; no production server-side `commands/execute` endpoint or `CommandAgent` adapter is composed.
4. The exact candidate's own validation contract states this directly: `rust/migration/validation/gpui-desktop-backend-contract.md:35` says `commands/execute` is consumed but **not composed**, and `:65` records GPUI-BC-004 as the requirement to compose a real production `CommandAgent` adapter.
5. Exact grep in `commands.log` found no production `"commands", "execute"` implementation.

Oracle authority: `packages/interaction/commands/src/index.ts:314-320` exposes `@Remote list`; `:360-430` exposes `@Remote execute` with admission misses returning `undefined`, durable `command/run`/`command/done`, attachment admission, and handler settlement.

Therefore every slash-command execution surface in this lane is already failing before command-specific behavior is reached. This is a central2af regression/change relative to fleet45 rather than a byte-for-byte recurrence of the fleet45 direct-handler defects.

## Defects

### CEF50-01 — `commands/execute` is not composed and the two command registries are disconnected (critical; new/changed at 2af33fae)

Evidence:

- `rust/migration/validation/gpui-desktop-backend-contract.md:35,65`
- `rust/apps/dsh/src/desktop_remote.rs:748-823`
- `rust/apps/web/src/backend.rs:2219-2223,2544,5063-5070`
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs:982-1014`
- exact no-hit grep in `commands.log`

Reproduction: launch desktop/GPUI, open a session, submit `/compact`, `/feedback text`, or `/export`. The shell posts to `commands/execute`, but the production host has no such implementation. Impact: all compact/feedback/export command execution fails; even `commands/list` reads the wrong registry.

### CEF50-02 — `/compact` remains non-oracle and nonfunctional through the hollow command mirror (major; fleet45 CEF-01 residual but changed)

Evidence:

- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:83-100` projects `agent` as only `id`, `sessionId`, and `session.id`.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:5942-5963` passes that plain object directly to the legacy command handler.
- `node_worker.rs:4708-4773` has no `compaction` projection; `:4798-4809` can produce only scope data or a methodless `{}` for a named but unprojected service.
- Oracle `packages/compaction/command-compact/src/index.ts:60-79` requires `ctx.compaction.compactNow(invocation.agent, ...)`; `:69` returns `No compactable history yet.` for a fresh session.

Even if CEF50-01 were fixed, the mirrored invocation cannot call the real compaction seam with a real Agent. The fleet45 direct unsupported fallback is gone, but the user-visible command is still broken, not fixed.

### CEF50-03 — `/feedback` cannot append `feedback/record` through the mirrored hollow Session (major; fleet45 CEF-02 residual but changed)

Evidence:

- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:83-100` creates `session` as a plain object with only `id`.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:5955-5962` forwards that object as `invocation.agent`.
- Oracle `packages/feedback/command-feedback/src/index.ts:59-64` calls `session.append('feedback/record', ...)`; `:74-82` acknowledges with `getOrCreateAnonymousUserId()`; `:118-127` registers `recordInput:false`.

The old fleet45 direct literal-`anonymous`/`feedback` implementation is deleted, but there is no faithful production replacement. A mirrored invocation would fail at `session.append` before any durable event. Privacy wiring is only pass-shaped: the native runtime preserves `record_input=false` (`runtime.rs:757-764`) and the mirror carries `record_input`, but production execution cannot reach it.

### CEF50-04 — detached/no-input unmatched admission remains silent (major; fleet45 CEF-03 residual)

Evidence:

- `rust/apps/dsh-gpui/src/main.rs:12116-12136` executes `session.command(line).await` inside `if let Err(error)` only; `Ok(false)` is discarded.
- `rust/crates/api/session-controller/src/units/u003/session.rs:650-670` correctly exposes command admission as `RemoteResult<bool>`.
- The correct shared mapping exists at `rust/crates/client/ui-commands/src/units/u144b/surface.rs:601-623` (`None` -> `unknown or malformed command: {line}`), but this production GPUI function does not use it.

Reproduction: make a visible bare no-input command fail Host admission, then type or menu-pick it. Oracle shows an unknown/malformed error; candidate emits no local notice. CEF50-01 currently masks this, but it remains a real GPUI defect once execution exists.

### CEF50-05 — successful `/export` still has no GPUI download/modal hook (major; fleet45 CEF-04 residual)

Evidence:

- `rust/apps/dsh-gpui/src/main.rs:12116-12136` performs no post-success action after `session.command`.
- Exact grep in `commands.log` found no production `command/executed` listener in `rust/apps/dsh-gpui`, `rust/apps/web/src`, or `rust/apps/dsh/src`.
- Oracle `packages/session-query/session-log-export/src/client/index.ts:82-84` listens for successful `command/executed` events for `export` and invokes `controller.download`; `controller.ts:113-126` HEADs the export route with `includeDescendants=true` and invokes browser save/modal behavior.

### CEF50-06 — session-menu download writes fixed JSON instead of the oracle ZIP flow (major; fleet45 CEF-05 residual)

Evidence: `rust/apps/dsh-gpui/src/main.rs:20139-20149` serializes the in-memory snapshot with `serde_json::to_string_pretty` and writes/overwrites `$HOME/Downloads/dsh-session-log.json`, silently ignoring write failure.

Oracle `packages/session-query/session-log-export/src/client/index.ts:62-71` registers the session-header download action through `SessionLogDownloadController`; `controller.ts:113-126` performs the authenticated `includeDescendants=true` ZIP download flow. The candidate artifact type, content, error behavior, descendant/attachment coverage, and save/modal behavior all differ.

### CEF50-07 — the production hybrid export archive path is unavailable/non-equivalent and not streaming (major; fleet45 CEF-06 changed/superseded)

The inactive Rust-native archive port is no longer the important production-path evidence because `@deepseek-ai/dsh-session-log-export` is an admitted legacy module. The production defect has moved to the hybrid bridge:

- `rust/crates/cordis/src/js_bridge/node_worker.rs:4708-4773` has no faithful `sessionQuery`, `sessionPersistence`, `attachments`, or `sessions` projection.
- `node_worker.rs:4798-4809` falls back to scope data or `{}` for named services, not live methods.
- Oracle `packages/session-query/session-log-export/src/index.ts:187-225` requires those services before returning `streamSessionLogZip`.
- `node_worker.rs:5995-5999` serializes any Response with `await response.arrayBuffer()` and base64; the Rust mirror decodes another complete body. Oracle `archive.ts:620-690` streams compressed entries incrementally with bounded backpressure.

Thus the old inactive Rust implementation is stale as the primary explanation, but the export route still cannot faithfully produce the oracle ZIP and loses bounded streaming behavior.

### CEF50-08 — export route desktop-owner authentication remains uncomposed (major; fleet45 CEF-07 residual)

Evidence:

- `rust/apps/dsh/src/desktop.rs:166-168` uses the private secret only for RPC `DesktopAdmission`.
- `desktop.rs:245-253` attaches the composition webserver; `rust/crates/boot/app-boot/src/units/u093a/factories.rs:607-615` installs Connection webserver admission on that webserver.
- Exact grep in `commands.log` found no `authentication-desktop` composition in bundles, boot, or `apps/dsh`.
- Oracle `apps/desktop-host/src/index.ts:159-164` activates `DesktopAuthentication` and validates its startup credential; provider behavior is `packages/host/authentication-desktop/src/index.ts:23-41`.

The private `dsh-desktop-session` cookie therefore still is not an owner credential for required web routes such as `/api/session.export`; the export route fails authentication before archive generation.

## Related observation, not counted as a lane defect

`rust/apps/dsh-gpui/src/main.rs:20171-20179` implements the session-header Feedback row by opening the GitHub issues URL externally. The oracle feedback menu path opens the composed `feedbackUi` surface (`packages/session-query/session-log-export/src/client/index.ts:74-80`). This may belong to a broader session-menu/feedback-ui lane and is not included in `defect_count` here.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| surface | verdict |
|---|---|
| exact-candidate static source discipline | pass |
| runtime freshness / hash-verified execution | **blocked** (manifest absent) |
| `commands/execute` production endpoint | **fail CEF50-01** |
| boot/backend command-registry unity | **fail CEF50-01** |
| `/compact` production execution | **fail CEF50-02** |
| `/feedback` durable execution | **fail CEF50-03** |
| feedback `recordInput:false` privacy | pass-shaped but unreachable |
| Host unmatched admission core | pass-shaped but unreachable |
| GPUI detached unmatched surfacing | **fail CEF50-04** |
| `/export` post-success download/modal | **fail CEF50-05** |
| session-menu download artifact | **fail CEF50-06** |
| export archive service equivalence | **fail CEF50-07** |
| export archive streaming/backpressure | **fail CEF50-07** |
| export route desktop-owner authentication | **fail CEF50-08** |
| fleet45 inactive Rust-native archive port | stale/superseded by CEF50-07 |

## Artifact discipline and cleanup

Only small text/JSON excerpts and logs were written in this lane directory. No binaries, `node_modules`, payload caches, `.tmp` extraction trees, target directories, or large runtime state were copied. No product source was edited; no commit, push, PR, branch switch, worktree, cargo build, dependency install, broad test suite, or runtime process launch was performed.
