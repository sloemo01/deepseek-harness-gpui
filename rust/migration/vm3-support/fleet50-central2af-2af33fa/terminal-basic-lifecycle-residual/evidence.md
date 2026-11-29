# fleet50 terminal-basic-lifecycle-residual evidence

Lane: `terminal-basic-lifecycle-residual`  
Candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (`Keep browser resize observers safe across session navigation`, 2026-11-29T00:37:51-08:00)  
Oracle checkout observed at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/terminal-basic-lifecycle-residual`

## Method and freshness

Static comparison used exact immutable candidate source through `git show 2af33fae601a4cfcadca2582fa313f4737286564:path`, extracted read-only under `/tmp/dsh50-terminal-static`, not the mutable parent checkout. Oracle comparison used the TypeScript/React checkout files listed below. No product source was edited; no cargo build, broad test suite, dependency installation, worktree, commit, push, or PR was used.

The fleet50 manifest was absent at the first checks and was polled at one-minute intervals (`manifest-poll.jsonl`). It appeared by `2026-11-29T08:53:39Z`. The manifest and both binary hashes/sizes/mtimes were verified before runtime launch in `binary-verification.json`:

- `candidate_commit` / `validation_head`: exactly `2af33fae601a4cfcadca2582fa313f4737286564`
- `built_at`: `2026-11-29T08:54:13.563823+00:00`
- `dsh`: sha256 `d2f7da81d0f264f50e8178990d841dba2b2f0a37f4696bedb2e5aa564042a370`, size 57,361,360, mtime `2026-11-29T08:54:13.434853Z`
- `dsh-gpui`: sha256 `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f`, size 59,251,584, mtime `2026-11-29T08:54:13.474275Z`

Runtime launch attempts are serialized with mkdir lock `/tmp/dsh50-runtime-lock`; no lane lock was stolen. The exact launch/probe outcome is recorded in `runtime-probe-exits.json`, `runtime-*.jsonl`, and `logs/` if the lock was acquired, or in the runtime section of `result.json` if it remained blocked by contention.

## Exact candidate versus oracle findings

### Residual / changed defects

1. **T50-1 — Abrupt attachment drop does not broadcast control release** (residual; runtime probeable). Oracle `packages/api/terminal-controller/src/terminal.ts:93-121` uses `finally` to clear control and broadcast. Candidate `/tmp/dsh50-terminal-static/rust/crates/api/terminal-controller/src/units/u004b/terminal.rs` `TerminalAttachment::drop` aborts, closes follower, removes follower/controller but has no `broadcast_state()`. Candidate gateway close path `/tmp/dsh50-terminal-static/rust/crates/api/gateway/src/units/u001/stream_server.rs:455-465` cancels/fails streams and aborts stream completion, while `/tmp/dsh50-terminal-static/rust/apps/web/src/backend.rs:3220-3233` only reaches `attachment.detach().await` after the pump loop.
2. **T50-2 — Terminal list/watch order is nondeterministic** (residual). Oracle `packages/api/terminal-controller/src/index.ts:178-243` has insertion-ordered `Map` semantics. Candidate `/tmp/dsh50-terminal-static/rust/crates/api/terminal-controller/src/units/u004b/controller.rs` stores `terminals` in a `HashMap` and `list_from_owners` collects `.values()` with no ordering.
3. **T50-3 — Agent terminal capacity check remains non-atomic across concurrent opens** (residual but changed/narrowed). Oracle `packages/api/terminal-controller/src/index.ts:409-432` serializes allocation through pending state. Candidate agent path in `controller.rs:428-478` calls `require_capacity` before inserting `agent_pending`/`begin_pending` but does not take `owner.allocation_lock`; exact `apps/dsh-gpui/src/launch.rs:61-66` creates a two-worker multi-thread Tokio runtime, so check/reservation can overlap truly in parallel. Committed-close rollback at `controller.rs:996-1006` is improved, but does not make the capacity check atomic.
4. **T50-4 — Retry after terminal-list failure returns cached failure** (residual). Oracle `packages/api/terminal-controller/src/client/model.ts:119-153` forces fresh inventory reload after a failed read. Candidate `/tmp/dsh50-terminal-static/rust/crates/api/terminal-controller/src/units/u004c/model.rs:221-239` always calls `inventory.read(false)` on the existing-terminal path; `/tmp/dsh50-terminal-static/rust/crates/api/terminal-controller/src/units/u004c/inventory.rs:73-80` returns cached failure when force is false.
5. **T50-5 — Ended-terminal “New terminal” opens an additional tab instead of replacing/recovering** (residual). Oracle `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:24-68` presents terminal-missing recovery semantics. Candidate `/tmp/dsh50-terminal-static/rust/apps/dsh-gpui/src/main.rs:15863-15880` invokes `open_terminal(None, ...)`, and `main.rs:13570-13618` always creates a fresh UUID/content id.
6. **T50-6 — Missing-terminal recovery/empty state is absent** (residual). Oracle terminal.tsx:24-68 has explicit missing/ended presentation. Candidate `main.rs:15904-15994` renders only static output rows plus a bottom error; no missing-terminal recovery empty state exists.
7. **T50-7 — Agent roster removal bypasses close/unmount cleanup** (residual). Oracle `packages/client/ui-sidebar-terminal/src/client/index.ts:72-125` and `packages/client/ui-sidebar-right/src/client/service.ts:453-464` route close through registered close handling. Candidate `main.rs:14159-14167` removes views/presentations/scrolls and closes layout keys but does not call `service.close` or `presentation.unmount`; `TerminalPresentation::unmount` in `apps/dsh-gpui/src/terminal.rs:251-267` owns detach cleanup.
8. **T50-8 — Startup refresh is not coalesced; fresh terminal can remain read-only** (residual). Oracle `client/index.ts:95-118` refreshes through the model loading/refresh mechanism. Candidate `/tmp/dsh50-terminal-static/rust/crates/api/terminal-controller/src/units/u004c/client.rs:157-160` spawns an unjoined `refresh()` in the factory, while `model.rs:164-180` can independently spawn refresh at mount. `operation_lock` serializes operations but does not coalesce/join callers, so duplicate/stale refresh completion can still leave creation state wrong.
9. **T50-9 — Dispose lacks cleanup quiescence** (residual, broadened). Oracle `client/model.ts:304-343`, `client/inventory.ts:101-119`, and `client/roster.ts:121-132` await/join cleanup. Candidate `model.rs:728-765` only aborts lifetime/connection/attachment and clears render state; `inventory.rs:266-275` marks disposed/clears items without awaiting pending loads; `roster.rs:257-277` aborts entry tasks without joining; `client.rs:565-617` drains views/holds/rosters/closing/releasing but not inventories.
10. **T50-10 — Keyboard/paste encoding is not xterm parity** (residual). Oracle `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:72-121` uses xterm input handling, including terminal key encoding and bracketed paste behavior. Candidate `main.rs:14034-14081` manually maps a few keys (`tab`, arrows, etc.) and paste writes clipboard text with a boolean; exact grep evidence (`static-integration-absence.txt`) shows no xterm parity helper integration in GPUI main/terminal.
11. **T50-11 — Output is not selectable/copyable like xterm** (residual). Oracle xterm rendering supports pointer selection/copy. Candidate `main.rs:15904-15994` renders terminal output as static styled text rows; no selection/copy equivalent exists.
12. **T50-12 — Shell discovery ordering regression** (new at candidate). Oracle `packages/api/terminal-controller/src/shells.ts:48-77` uses insertion-ordered discovery, preserving default-first/candidate order. Candidate `/tmp/dsh50-terminal-static/rust/crates/api/terminal-controller/src/units/u004b/shells.rs` inserts into `BTreeMap` and returns `shells.into_values().collect()`, alphabetically ordering shell kinds. This is user-visible because `client.rs:259-263` falls back to `shells.first()` and `main.rs:16280-16304` renders `terminal_shells` order in the shell menu. The fleet45-to-candidate diff evidence shows this ordering regression was introduced by candidate-era remediation.

### Fixed or improved revalidation

- Fleet45 **T45-9 / STS-005 close/create ordering is fixed statically**: candidate `model.rs:705-710` explicitly joins the refresh/create critical section (`operation_lock`) before `remote.close`, matching the oracle's `await this.creation` ordering. Host close/create overlap is further improved by pending waits in `controller.rs:595-605` and rollback in `controller.rs:996-1006`.
- Attach baseline ordering is improved statically: candidate `terminal.rs` publishes controller state and broadcasts before follower insertion/snapshot baseline construction inside the operation critical section.
- Input acknowledgement/sequence-gap mechanism is present in candidate `terminal.rs`; runtime probe verifies actual wire behavior if completed.

## Reproduction / probe outline

The adapted exact runtime harness is stored in this artifact directory:

- `host_supervisor.py` — spawns `/Users/devin/dsh-fleet50-runtime/dsh desktop-host` with isolated runtime/project/workspace/home under `/tmp/dsh50-terminal-basic-lifecycle-host` and desktop-auth fd-3 control channel.
- `probe_basic.py` — session create, environment, shell discovery, create/list/idempotent create, websocket attach baseline, input/ack/output marker, resize ack, sequence-gap error, rename, close/reclose/list cleanup.
- `probe_attach_abort.py` — two attachments, abrupt TCP close of controller, observes whether remaining follower receives control-release state broadcast.
- `probe_lifecycle.py` — watch ordering, explicit close, exited terminal close retention, 16 close/create overlap iterations, host SIGTERM/restart retention.
- `run-runtime-validation.sh` — acquires `/tmp/dsh50-runtime-lock` by atomic mkdir, writes owner/pid, runs the probes, kills the host tree, removes lock.

No GUI process is launched outside this lock. Static sidebar evidence is exact-source because runtime GUI driving was not required to establish the already-proven presentation defects.

## Pass/fail matrix

See machine-readable `pass-fail-matrix.json`. Summary: close/create ordering and baseline publication pass static revalidation; attach/input wire mechanisms are runtime-probed when available; 12 defects remain open (11 residual/changed plus 1 new shell-order regression). Overall lane status is **fail** because defects remain.

## Commands and timestamps

`commands.log` records the exact validation commands. Key timestamps are in `binary-verification.json`, `manifest-poll.jsonl`, `logs/*-at.txt`, and runtime JSONL event timestamps. `static-source-extracts.txt`, `oracle-source-extracts.txt`, `static-integration-absence.txt`, and `fleet45-to-candidate-terminal-diff-evidence.txt` contain the exact source excerpts used for the comparisons.

## Fresh runtime outcome (exact candidate binary)

Runtime serialization lock `/tmp/dsh50-runtime-lock` was acquired at `2026-11-29T09:03:03Z` and released at `2026-11-29T09:03:23Z`. Host launch was requested at `2026-11-29T09:03:03Z`; host ready at `2026-11-29T09:03:04Z`. All four probe programs exited 0 (`runtime-probe-exits.json`). No stale binary was used.

Positive runtime revalidation:

- `terminal/shells`, `terminal/environment`, create/idempotent create, websocket attach snapshot, typed input ack, end-to-end shell output marker, resize ack, sequence-gap error, rename, close/reclose, and list-after-close all completed (`runtime-terminal-e2e.jsonl`).
- Sixteen close/create overlap iterations produced `leak_count: 0`; two iterations had close finish before create and were rejected as closed rather than leaking (`runtime-lifecycle-probes.jsonl`). This corroborates the static close/create fix.
- Exited-terminal close removed the exited terminal, and postrestart list count was zero.

Runtime-confirmed defects:

- **T50-1:** abrupt controller TCP close produced `state_broadcast: false` and zero follower frames (`runtime-attach-abort.jsonl`).
- **T50-2:** created order `[order-a, order-b, order-c]` listed as `[order-b, order-a, order-c]`, `matches: false` (`runtime-lifecycle-probes.jsonl`).
- **T50-12:** `terminal/shells` returned `[bash, zsh]` even though the default created terminal shell was `zsh` (`runtime-terminal-e2e.jsonl`), confirming exposed alphabetic shell ordering.
