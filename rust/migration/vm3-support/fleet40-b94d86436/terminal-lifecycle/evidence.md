# Lane `terminal-lifecycle` evidence

## Scope and constraints

Validated terminal restart/replacement, close/list cleanup, orphan behavior, roster behavior, and sidebar terminal presentation against the TypeScript/React oracle. This lane performed validation only: no product source edits, no commits, pushes, PRs, branch switches, cargo builds, dependency installs, or worktrees.

## Freshness and provenance

- Central Rust commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite`), committed `2026-11-28T19:33:28-08:00`.
- Parent Rust checkout remained at `57a22bc1c9747bb065bf72aa8a7435697f503641`; exact central source was read with `git show`, never by switching branches.
- TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`2026-11-22T16:50:28+08:00`).
- Exact-commit Rust snapshots and oracle copies are under `reference/`; line references below are valid in those copies and in the repository paths named.
- Static analysis timestamp: `2026-11-29T03:43Z`.
- Manifest initially absent at `2026-11-29T03:47:13Z`; observed present at `2026-11-29T03:48:47Z` (`logs/manifest-poll.log`).
- Manifest copy: `logs/build-manifest.json`; `central_commit` is exactly the required commit; `binary_built_at=2026-11-29T03:47:29Z`.
- Verified runtime Host binary: `/Users/devin/dsh-fleet40-runtime/bin/dsh`, sha256 `88e21c83a448a8bb338eefc3829670fc96866879481caa1d96ed1119c78821a0`, size `58088320`, mtime `2026-11-29T03:47:08.329670Z`.
- Verified GPUI binary: `/Users/devin/dsh-fleet40-runtime/bin/dsh-gpui`, sha256 `c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a`, size `52269216`, mtime `2026-11-29T03:47:29.457166Z`.
- Both sha256 values and mtimes matched the manifest exactly (`logs/binary-verification.log`).

## Runtime composition and timestamps

The runtime probes used the verified `dsh` binary in `desktop-host` mode. `host_supervisor.py` emulates the desktop shell control channel exactly: inherited fd 3, newline-delimited JSON, `desktop-auth` secret, then unary HTTP RPC plus the `remote.mux` websocket used by the native client.

Runtime composition evidence: central `rust/apps/dsh/src/desktop_remote.rs:678-680` opens native `dsh_app_web::backend::BrowserBackend`; lines 733-738 register `terminal/shells`, `terminal/environment`, `terminal/list`, `terminal/create`, `terminal/rename`, and `terminal/close` (`reference/rust/app/desktop_remote_excerpt.txt`). The probes used those endpoints plus `terminal/attach` and `terminal/watch` over the mux. The runtime failures reproduce exact central Rust implementation defects. The broader profile's legacy admission for `@deepseek-ai/dsh-api-terminal-controller` remains a composition caveat, but it does not explain away these native desktop endpoint results.

Exact runtime timeline (`logs/timestamps.log`):

- Initial headless Host launch: `2026-11-29T03:58:32Z`.
- First lifecycle probe: `2026-11-29T04:00:48Z` to `04:00:52Z`, exit 0.
- First Host restart launch/post-restart probe: `2026-11-29T04:01:22Z`/`04:01:29Z`.
- Confirming probe after patching the artifact log writer: `2026-11-29T04:02:12Z` to `04:02:15Z`, exit 0.
- Final restart Host launch: `2026-11-29T04:02:27Z`; post-restart probe completed `04:02:32Z`.
- Lane Host stopped and `/tmp/dsh40-terminal-lifecycle-host` removed: `2026-11-29T04:02:44Z`.

No GUI screenshot timestamps exist because no GPUI screenshot was captured; see the visual-evidence limitation below.

## Exact commands run

Representative exact commands and scripts are preserved in the artifact:

```sh
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/terminal-lifecycle
ls -la /Users/devin/dsh-fleet40-runtime/build-manifest.json
git -C /Users/devin/repos/deepseek-harness-gpui rev-parse HEAD
git -C /Users/devin/repos/deepseek-harness-gpui ls-tree -r --name-only b94d86436aaa20a324f00ddacd43788c1bc2ffb0 rust
git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:<path>
git -C /Users/devin/repos/deepseek-harness-gpui log -1 --format='%H %cI' b94d86436aaa20a324f00ddacd43788c1bc2ffb0
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
git -C /Users/devin/repos/deepseek-harness log -1 --format=%cI HEAD
python3 /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/terminal-lifecycle/host_supervisor.py
python3 /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/terminal-lifecycle/probe_lifecycle.py main
python3 /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/terminal-lifecycle/probe_lifecycle.py postrestart
python3 -m json.tool result.json
```

`probe_lifecycle.py` contains the exact RPC envelopes and websocket mux framing. `host_supervisor.py` contains the exact spawn/control-channel invocation. Both are small text artifacts.

## Runtime results

Machine-readable details: `runtime-lifecycle-probes.jsonl` and `runtime-summary.json`.

### Runtime-confirmed defects

1. **TL-D1 close/create orphan race confirmed.** The confirming run executed 16 overlapping create/close iterations. Seven left a running terminal in `terminal/list` after close. In the clearest cases (`race-0`, `race-1`, `race-4`, `race-5`), `terminal/create` returned the error `Terminal was closed in this Session` while `terminal/list` still contained the same id in state `running`. A second explicit close removed it. This is precisely the lost-close/orphan behavior: the create caller sees failure, but the process is alive and retained.
2. **TL-D9 nondeterministic list order confirmed.** Sequential creates were `order-a`, `order-b`, `order-c`. `terminal/list` returned `order-b`, `order-c`, `order-a` in the confirming probe run, not insertion order.

### Runtime passes / negative results

- Explicit close of running `order-b` removed it from `terminal/list`; unrelated `order-c`/`order-a` remained.
- An attached terminal receiving `exit 7\n` produced a `state` frame with `state=exited`, `exitCode=7`, `writable=false`; list agreed. Explicit close after exit removed the retained record.
- Restart behavior at Host inventory level matched the oracle note: before SIGTERM, list contained `order-c`, `restart-retained-probe`, and `order-a`; after a fresh Host using the same project/home, `terminal/list` returned `[]`. PTYs were not resurrected. The final Host exited with code 0. Direct shell child PIDs observed before the first shutdown (`14412`, `14414`, `14442`) were absent from `ps` afterward; that process observation is recorded in `runtime-summary.json` but was not part of the automated JSONL stream.
- These runtime passes do not overcome the critical and major defects below.

### Visual-evidence limitation

No GPUI terminal screenshot was captured. `/tmp/dsh40-ui-lock` remained occupied by other lanes whenever checked; sibling GUI lanes were simultaneously hitting backend startup/connection-refused failures (`logs/sibling-gpui-backend-excerpt.log`, `screenshots/sibling-central-gpui-backend-not-ready.png`). This is an evidence limitation, not a pass. The visual defects TL-D5 through TL-D8 are exact mechanical source mismatches rather than screenshot-confirmed runtime observations.

During early lock contention, this lane removed one stale lock directory only after its owner pid check failed; a later apparently stale lock was not removed because another lane's GUI process was still present. No active lock was stolen. The lane never acquired the UI lock and never drove the GUI.

## Oracle authority used

1. `packages/api/terminal-controller/src/index.ts` — Host create/list/watch/close/allocation/dispose behavior.
2. `packages/api/terminal-controller/src/retention.ts` — unattended hold/idle cleanup state machine.
3. `packages/api/terminal-controller/src/client/index.ts` — persistent close requests, bindings, holds, roster reconciliation, recovery filtering.
4. `packages/api/terminal-controller/src/client/model.ts` — creation/retry/attach/close view lifecycle.
5. `packages/api/terminal-controller/src/client/inventory.ts` and `roster.ts` — list cache and roster reconciliation.
6. `packages/client/ui-sidebar-terminal/src/client/terminal.tsx`, `TerminalGuide.tsx`, `TerminalTitle.tsx`, `locales.ts`, `terminal.module.css` — sidebar presentation.
7. `.agents/notes/implemented/feature/2026-09-09-web-sidebar-terminal.md` lines 19-23 — close persistence, uncertain-create close, Host closed-ID semantics.
8. `.agents/notes/implemented/feature/2026-09-14-unattended-browser-terminal-reclamation.md` lines 73-90 — holds, idle reclamation, returning-window behavior.
9. `.agents/notes/implemented/feature/2026-10-12-agent-terminal-panel.md` lines 140-143 — Agent terminal roster presentation and disappearance behavior.

## Mechanical pass/fail matrix

| Behavior | Verdict | Evidence |
|---|---|---|
| Host close waits pending creation and cannot orphan/revive a closed id | **fail, runtime-confirmed** | TL-D1; 7/16 overlapping probes leaked running terminals |
| Failed/pending allocations are listed, quota-counted and cleaned | **fail, static** | TL-D2 |
| Session-owner cleanup failure remains retryable | **fail, static** | TL-D3 |
| Explicit tab close persists request first, removes tab synchronously, cleans in background | pass static; Host close runtime pass | Rust `api/client.rs:268-316,462-531` mirrors oracle `client/index.ts:193-213,286-311`; runtime close removed running/exited terminals |
| Inventory roster reconciliation drops unlisted entries and preserves in-flight mutations | pass static; restart inventory runtime pass | Rust `api/inventory.rs:199-248` vs oracle `inventory.ts:69-99`; fresh Host restart returned `[]` |
| Retry after discovery failure forces a new list | **fail, static** | TL-D4 |
| Unattended retention uses holds, positive idle observations, cleanup retry | pass static, not runtime-soaked | Rust `api/host_retention.rs:58-257` vs oracle `retention.ts:31-131` |
| Agent terminal auto-open on roster | pass static | Rust `app/main.rs:11824-11850` vs oracle `ui-sidebar-terminal/index.ts:103-112` |
| Agent terminal disappearance cleanup | **fail, static** | TL-D7 |
| Ended terminal New terminal replacement | **fail, static** | TL-D5 |
| Missing-terminal empty state | **fail, static** | TL-D6 |
| Guide/shell-menu static geometry and copy | pass with limits | Rust `app/main.rs:13815-13961` mechanically matches oracle `TerminalGuide.tsx`/CSS major values (20px trigger, align-end menu, 144-360px width, 34px rows); not screenshot-verified |
| English sidebar copy | pass static | Rust `sidebar/locales.rs:53-116` matches oracle `locales.ts:32-52` for lifecycle/presentation strings |
| Single measured cursor presentation | **fail, static** | TL-D8 |
| Host list publication order deterministic/insertion ordered | **fail, runtime-confirmed** | TL-D9; creation order a,b,c listed b,c,a |
| Host restart does not restore PTYs but cleans inventory | pass runtime | pre-restart 3 terminals; post-restart list `[]` |
| Exited terminal explicit close cleanup | pass runtime | `exitCode=7` state observed, close removed retained record |

## Defects and reproduction

The machine-readable canonical defect list is `result.json`. Summary:

- **TL-D1 critical, runtime-confirmed:** close during create can orphan a committed terminal. Oracle Host records closure then awaits pending creation (`oracle/api/host_index.ts:354-369`) and the oracle client also awaits creation (`oracle/api/model.ts:308-320`). Rust has no pending ownership (`rust/api/host_controller.rs:137-143`), close does not wait (`437-477`), and once closure is marked during allocation the commit path can insert a terminal before `requireOpen` and neither remove nor terminate it when `requireOpen` fails (`710-764`). View close also does not await creation (`rust/api/model.rs:693-720`). Runtime repro: start `terminal/create`, call `terminal/close` for the same caller-generated id 0-1 ms later; observe create fail `Terminal was closed in this Session` while `terminal/list` still reports the id running.
- **TL-D2 critical, static:** pending/failed allocation lifecycle absent. Oracle counts pending/allocations (`host_index.ts:409-410`) and cleans failed allocations through `TerminalRetention` (`536-568`); Rust allocations are never inserted, carry no cleanup owner, are dropped without close (`host_controller.rs:465-470,594-598`), and capacity omits pending creation ownership (`658-668`). Reproduction for a fix lane: force post-spawn cancellation/startup failure or combine user/agent creates near configured limits.
- **TL-D3 critical, static:** owner disposal failure loses retry ownership. Oracle clears owner only after successful disposal (`host_index.ts:386-402`); Rust removes/drains first (`host_controller.rs:573-599`). Reproduction for a fix lane: make provider termination fail during Session owner disposal.
- **TL-D4 major, static:** retry uses cached list failure. Oracle passes `retry` into `inventory.read` (`oracle/api/model.ts:124-151`); Rust always passes false (`rust/api/model.rs:221-239`), hitting the cached-failure branch (`rust/api/inventory.rs:73-80`).
- **TL-D5 major, static:** New terminal after exit is not a replacement. Oracle uses `replaceTab: true` (`oracle/sidebar/terminal.tsx:31-34,53-64`); Rust always opens another tab (`rust/app/main.rs:11246-11260,13513-13529`).
- **TL-D6 major, static:** missing-terminal empty state not wired. Oracle returns the centered empty state (`oracle/sidebar/terminal.tsx:36-45`); Rust `main.rs` has no `missingTerminal` reference, and `rust/sidebar/view.rs:263-302` is unused.
- **TL-D7 major, static:** roster-triggered Agent tab disappearance bypasses close cleanup. Oracle `closeIn` invokes the registered close handler (`oracle/sidebar/index.ts:116-125`; ui-sidebar-right `service.ts:453-464`); Rust directly deletes layout/cache entries and drops the presentation without invoking detach (`rust/app/main.rs:11790-11821`). `TerminalPresentation::unmount` is the code path that invokes detach (`rust/app/terminal.rs:251-267`); merely dropping the presentation does not.
- **TL-D8 minor, static:** two cursor overlays, one unscaled (`rust/app/main.rs:13574-13588` plus `13619-13636`) vs oracle's single xterm cursor (`oracle/sidebar/terminal.module.css:11-19`).
- **TL-D9 minor, runtime-confirmed:** Host list order uses unordered `HashMap` (`rust/api/host_controller.rs:140,1004-1010`) vs oracle insertion-ordered `Map` (`oracle/api/host_index.ts:178-183`). Runtime order mismatch observed in both probe runs.

## Static parity notes

- Persistent close requests use the oracle key prefix `dsh.terminal.close.v1.`, per-id records, recovery validation, and startup retry (`rust/api/close_requests.rs`; `rust/api/client.rs:60-110`).
- `FileKeyValueStorage` is an explicit native analog of browser localStorage with atomic file replacement (`rust/app/terminal.rs:32-108`), instantiated at `rust/app/main.rs:18241-18245`.
- Roster streams are reference-counted and drop with the last watcher (`rust/api/roster.rs`), broadly matching oracle `roster.ts`; this does not excuse TL-D7/TL-D9.
- Shell guide copy and shell-selection mechanics are close mechanically, but no screenshot or live GPUI visual comparison was possible in this lane.

## Artifact hygiene and cleanup

- Artifact size is about 2.7 MB, dominated by small exact source extracts and one sibling PNG screenshot. No binaries, node_modules, isolated-home payload caches, extraction trees, target directories, or copied isolated homes are present.
- `/tmp/dsh40-terminal-lifecycle-host` was deleted after the final post-restart probe.
- The lane-specific Host was stopped by exact pid; no broad `pkill` was used by this lane.
- `run-runtime-validation.sh` and `ui-driver.swift` remain unused GUI artifacts; they did not drive this validation.
