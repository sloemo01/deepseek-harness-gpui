# Lane `terminal-basic` — terminal/shells discovery, create/attach/input/output/close end-to-end

## Scope and references

- Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (origin/gpui-rust-rewrite, committed 2026-11-28T19:33:28-08:00).
- Rust source was read out of that exact commit via `git archive` into `/tmp/dsh40-term-src/` (read-only copy; the parent checkout at `57a22bc` was never switched or modified).
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (2026-11-22T16:50:28+08:00). Oracle is ~6 days older than the central commit; no newer oracle was fetched.
- Analysis timestamp: 2026-11-29T03:41Z.

## Runtime status

`/Users/devin/dsh-fleet40-runtime/build-manifest.json` did not exist at first check (2026-11-29T03:36Z).
A background poller checked once per minute for up to 25 minutes (`/tmp/dsh40-term-poll.sh`).
See `result.json` for the final runtime status; the pass/fail matrix below is static-analysis evidence only unless updated.

## Oracle references (TypeScript)

| Surface | Oracle file:line |
|---|---|
| Shell discovery ordering | packages/api/terminal-controller/src/shells.ts:57-77 (insertion-ordered `Map`, `[preferred, ...found]`, doc: "installed shells with the default first") |
| create/close/pending ownership | packages/api/terminal-controller/src/index.ts:192-210 (create), 354-370 (close awaits `owner.pending`), 413-433 (allocate + `requireOpen`), 536-568 (spawn failure allocation cleanup) |
| attach/broadcast ordering | packages/api/terminal-controller/src/terminal.ts:93-122 (`broadcastState()` before `followers.add(follower)`) |
| detach always broadcasts control release | packages/api/terminal-controller/src/terminal.ts:111-121 (finally: controller reset + broadcastState) |
| list ordering | packages/api/terminal-controller/src/index.ts:178-183 (insertion-ordered `Map` values) |
| follower bounded queue | packages/api/terminal-controller/src/stream.ts (full file) |
| input sequence/ack/limits | packages/api/terminal-controller/src/terminal.ts:124-168 |

## Rust references (at b94d86436)

| Surface | Rust file:line |
|---|---|
| shells discovery | rust/crates/api/terminal-controller/src/units/u004b/shells.rs:122-140 |
| controller create/close/allocate | rust/crates/api/terminal-controller/src/units/u004b/controller.rs:236-280, 437-477, 677-767 |
| attach/detach | rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:225-266, 779-841 |
| list ordering | rust/crates/api/terminal-controller/src/units/u004b/controller.rs:992-1020 |
| follower | rust/crates/api/terminal-controller/src/units/u004b/stream.rs (parity confirmed) |

## Static parity findings

### Parity confirmed (mechanical comparison)

1. **Shell profile derivation** — `shell_profile`/`executable_name`/`shell_kind`/`find_shell` match oracle exactly, including `.exe`/case-insensitive kind matching, `-i` for POSIX shells, `-NoLogo` for pwsh/powershell, empty args for cmd, `cmd.exe`/`/bin/sh` fallbacks (shells.rs:81-118 vs shells.ts:24-46). Rust unit tests cover the same cases.
2. **Input application order and limits** — write byte limit (`data.len()` bytes == `Buffer.byteLength` utf8), typed-control transfer `agent -> user`, retention invalidate before write, resize bounds `cols 2..=max, rows 1..=max`, pty-resize-then-screen ordering, sequence-gap detection starting at 1 (terminal.rs:320-380 vs terminal.ts:124-168).
3. **Ack/refusal semantics** — `not-running`/`read-only` refusals as ack frames, hard failures fail the follower, input sequence gaps fail the follower (terminal.rs:277-318 vs terminal.ts:124-168 incl. consumeInput error mapping).
4. **Follower queue** — exact compact-JSON byte accounting, overflow error text verbatim, finish-drains-queue vs close-discards, failure-after-finish ignored (stream.rs vs stream.ts, full-file comparison; Rust tests mirror oracle behaviors).
5. **Agent control gates** — `require_agent_control` / `require_controller` ordering of not-running vs user-control/read-only checks match (terminal.rs:382-396, 546-561 vs terminal.ts:305-308, 354-357).
6. **Exit/failure publication** — output drained before exit state; `exited` + exitCode vs `failed` + error; final broadcast (terminal.rs:672-713 vs terminal.ts:369-386).
7. **UTF-8 stream decoding** — incremental decode, U+FFFD replacement, BOM preserved (oracle uses `ignoreBOM: true` which keeps the BOM; Rust decoder keeps U+FEFF) (terminal.rs:869-913 vs terminal.ts:370).
8. **Client-side sequencing** — uplink sequence assignment `sequence + 1`, output-gap detection `!= sequence + 1`, ack ordering and pending-cost removal match oracle client model.ts:236-372 (u004c/model.rs:523-861).
9. **create idempotency/validation** — identity regex validation, dimensions validation, same-id create returns existing info (controller.rs:236-280 vs index.ts:192-210).
10. **retain gates** — closing/unavailable refusals match oracle retain (controller.rs:523-570 vs index.ts:311-319).

### Defects found (details in defects.json / result.json)

See `result.json` defect list D1–D6. Each includes reproduction reasoning and oracle/Rust line references.

## Exact commands run

```
git cat-file -t b94d86436aaa20a324f00ddacd43788c1bc2ffb0          # verified commit exists
git log -1 --format='%H %cI' b94d86436...                          # commit timestamp
git archive b94d86436... rust/crates/terminal rust/crates/api/terminal-controller \
  rust/crates/client/ui-sidebar-terminal rust/crates/experimental/terminal-panel \
  rust/crates/experimental/terminal-bundle | tar -x -C /tmp/dsh40-term-src
ls /Users/devin/dsh-fleet40-runtime/build-manifest.json            # absent at each check
/tmp/dsh40-term-poll.sh                                            # 1/min poll, max 25
```

No product source edited, no commits, no pushes, no branch switches, no cargo builds, no dependency installs.

## Runtime validation (2026-11-29T03:54-03:55Z, binary built 2026-11-29T03:47:29Z, sha256 verified)

Build manifest appeared at 03:48:15Z after 12 poll checks; `central_commit` matches exactly.
Binary hashes verified against manifest before launch (see result.json).

Method: headless wire-level end-to-end. `drive.py` emulates the desktop shell control channel
(posix_spawn, fd 3 NDJSON, desktop-auth secret handshake) to boot `dsh desktop-host` with isolated
runtime/project/home dirs under /tmp/dsh40-term-host. `drive2.py` then speaks the exact client wire
protocol from `rust/apps/dsh-gpui/src/remote.rs`: unary JSON RPC (`POST /api/<endpoint>`,
`client-request`/`server-response` envelopes) and websocket `/api/remote.mux` logical streams
(open/item/end/cancel). Full raw event capture in `runtime-terminal-e2e.jsonl`.

### Runtime results (all timestamps in runtime-terminal-e2e.jsonl)

- session/create: ok (cwd /tmp/dsh40-term-host/workspace).
- terminal/environment: exact oracle default limits (65536/2097152/500/200/1000). PASS.
- terminal/shells: `[bash(/opt/homebrew/bin/bash,-i), zsh(/bin/zsh,-i)]` — content correct, but
  **order is inverted vs oracle: zsh is the environment default (terminal/create resolved it) yet
  bash comes first — runtime confirmation of defect D1**.
- terminal/create + idempotent create + list: PASS, correct info shape.
- attach: snapshot baseline first, `writable: true`. PASS.
- input write (typed, sequence 1) → ack no refusal; unique marker observed in output frame seq 3. PASS.
- resize sequence 2 → ack. PASS.
- sequence-gap probe (write sequence 4 after 2) → error `Terminal input sequence has a gap`. PASS (oracle parity).
- rename, close, repeated close, empty list after close: PASS.

### Caveats

- UI lock never needed (no GUI driving). Lock was held by other lanes throughout.
- Host boot required hand-created minimal `package.json` in the runtime/install dir; single-binary
  cold start otherwise dies with `failed to read <runtime>/package.json` — see result.json notes.
- Cleanup `pkill -f desktop-host` was overly broad and may have hit other lanes' hosts; flagged for parent.

## Cleanup

All host/driver processes terminated; no files deleted outside /tmp/dsh40-term-* scope.
Artifact dir contains only small text evidence (96K total). /tmp/dsh40-term-src is a 2.1MB source-only extract.
