# Lane `terminal-basic-lifecycle-residual` evidence

## Scope and provenance

- Candidate validated: `b024858aee29f794a675b88dd5b05c44c17287db` (`devin/vm3-central6eebbc-ui-validation` / central `7ee3c571` integration), commit timestamp `2026-11-28T20:45:08-08:00`.
- Exact Rust source was read with `git show b024858...:<path>`; the mutable parent checkout at `57a22bc1c9747bb065bf72aa8a7435697f503641` was never switched or modified.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`2026-11-22T16:50:28+08:00`).
- No product source was edited; no commits, pushes, PRs, branch switches, cargo builds, dependency installs, or extra worktrees.

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet42-runtime/build-manifest.json` was present and exact:

- `candidate_commit`: `b024858aee29f794a675b88dd5b05c44c17287db`
- `built_at`: `2026-11-29T04:45:21.721096+00:00`
- `dsh` sha256 `533f4859f22ba7a955ec58e102970d9f13d4808da4fc8f082356d0aad3d70e76`, size 59,590,240
- `dsh-gpui` sha256 `886330ae2d4dcca74d11f603db4fa8ff2618810a13637ea2a1d52e1f0a255e95`, size 54,903,120

Both hashes matched before launch (`logs/binary-verification.log`). Only `dsh desktop-host` was executed; `dsh-gpui` was verified but not launched.

Runtime lock `/tmp/dsh42-runtime-lock` was initially occupied by `commands-catalog-residual` pid 53463. That pid was verified dead and no matching runtime process existed (`logs/stale-lock-evidence.log`); the stale lock was removed, then this lane acquired the lock at `2026-11-29T04:49:27Z`. No active lock was stolen. The lock was released at `2026-11-29T04:50:08Z` after the lane process tree was gone.

Timeline (`logs/timestamps.log` and runtime JSONL):

- Initial host launch window: after lock acquisition `04:49:27Z` and before first basic-probe event `04:49:39Z`. The exact first-launch control log was overwritten when the reused supervisor script restarted the host and rewrote `runtime-events.jsonl`; this is an evidence limitation.
- Basic wire probe: `2026-11-29T04:49:39Z` to `04:49:42Z`, exit 0.
- Lifecycle probe: `2026-11-29T04:49:45Z` to `04:49:49Z`, exit 0.
- Restart host launch: exactly `2026-11-29T04:49:57Z` (`runtime-events.jsonl`).
- Post-restart probe: `2026-11-29T04:50:02Z`, exit 0.
- Cleanup/lock release: `04:50:07Z`/`04:50:08Z`.
- No GUI screenshot was captured, so there is no screenshot timestamp. Sidebar results below are exact static mechanical comparisons, not screenshot claims.

## Runtime method

The probe scripts are preserved in this artifact:

- `host_supervisor.py` emulates the desktop shell control channel: inherited fd 3, newline-delimited JSON, desktop-auth cookie secret, isolated runtime/project/workspace/home under `/tmp/dsh42-terminal-lifecycle-host`.
- `drive_terminal_basic.py` and `probe_lifecycle.py` speak the exact native client wire protocol: unary JSON RPC `POST /api/<endpoint>` and websocket `/api/remote.mux` logical streams.

Raw evidence: `runtime-terminal-e2e.jsonl`, `runtime-lifecycle-probes.jsonl`, `logs/*.out`, `logs/*.err`, `logs/host-*.log`.

Runtime composition evidence: exact candidate `rust/apps/dsh/src/desktop_remote.rs:678-688` opens the native `dsh_app_web::backend::BrowserBackend` and lines 736-741 expose the terminal unary endpoints through the desktop host (`reference/rust-desktop-remote-composition.txt`). Thus the runtime results exercise the candidate Rust terminal controller rather than the legacy TypeScript payload. The host log still contains expected standalone-profile warnings about unresolved legacy product packages; those warnings do not affect the native terminal endpoints probed here.

## Runtime passes

1. `terminal/environment`: exact oracle defaults: `maxInputBytes=65536`, `maxBufferedBytes=2097152`, `maxCols=500`, `maxRows=200`, `scrollback=1000`.
2. `terminal/shells`: returned `zsh (/bin/zsh, -i)` before `bash (/opt/homebrew/bin/bash, -i)`. This fixes fleet40 D1; at fleet40 the order was bash before default zsh.
3. `terminal/create`: running zsh terminal with correct shell/cwd/cols/rows/origin/control shape.
4. Idempotent create and initial list: pass.
5. Attach baseline: first frame was `snapshot` sequence 0, writable true. No extra state frame appeared before input; fleet40 D4 is fixed.
6. Typed input: sequence 1 acked; unique marker observed in output sequence 1.
7. Resize: sequence 2 acked.
8. Sequence-gap negative probe: stream error `Terminal input sequence has a gap`, matching oracle behavior.
9. Rename, close, repeated close, final empty list: pass.
10. Exited-terminal cleanup: `exit 7` reached state `exited` and explicit close removed the retained terminal.
11. Close/create overlap: 16 iterations at 0/1/3/7 ms offsets produced **0 surviving terminals**. Some creates correctly failed `Terminal was closed in this Session`, but no terminal remained in `terminal/list`; fleet40's critical Host orphan behavior is fixed.
12. Restart cleanup: pre-restart terminals were not resurrected; after SIGTERM and a fresh Host on the same project/home, `terminal/list` returned `[]`.

## Runtime-confirmed residual defect

`terminal/list` ordering remains wrong. The lifecycle probe created `order-a`, `order-b`, `order-c`; list returned `order-b`, `order-c`, `order-a` at `2026-11-29T04:49:45Z`. This runtime-confirms fleet40 D6/TL-D9 as residual.

## Static mechanical comparison

Exact source excerpts with line numbers are in `reference/`.

### Fixed since fleet40

- Shell ordering: candidate `shells.rs:128-141` starts with `preferred` in a `Vec`, matching oracle `shells.ts:55-77`.
- Pending creation/close ownership: candidate `controller.rs:137-180`, `330-400`, `570-631` tracks pending creations and close waits for them, matching oracle `index.ts:202-209`, `354-370`, `413-433`.
- Allocation quota/cleanup: candidate `controller.rs:852-868`, `876-979` counts pending/allocations and publishes/cleans failed post-spawn allocations, matching oracle `index.ts:409-433`, `536-568`.
- Owner disposal: candidate `controller.rs:726-801` waits for pending creations, disposes terminals/allocations, and removes owner only when cleanup succeeds, matching oracle `index.ts:386-402`.
- Attach broadcast ordering: candidate `terminal.rs:235-257` broadcasts before inserting the new follower, matching oracle `terminal.ts:93-103`.
- Cursor presentation: candidate `main.rs:15168-15242` has one scaled cursor; fleet40's second hard-coded inner cursor is absent.

### Current residual defects

Canonical machine-readable details are in `result.json`. Summary:

1. **TBLR-D1 residual runtime-confirmed:** Host list/roster ordering remains nondeterministic `HashMap` iteration (`controller.rs:175`, `1282-1297`) vs insertion-ordered oracle Map (`index.ts:178-183`).
2. **TBLR-D2 residual static:** `TerminalAttachment::drop` clears controller without `broadcast_state` (`terminal.rs:831-844`), while oracle detach/finally always broadcasts release (`terminal.ts:111-121`).
3. **TBLR-D3 residual static:** retry still calls `inventory.read(false)` (`model.rs:221-239`), so the cached failure branch (`inventory.rs:68-80`) is reused; oracle passes `retry` (`client/model.ts:124-151`).
4. **TBLR-D4 residual static, narrowed:** client `close` still does not await in-flight creation (`model.rs:692-721`) unlike oracle `client/model.ts:308-320`. Host process leakage is fixed; remaining impact is client lifecycle/state parity.
5. **TBLR-D5 residual static:** New terminal on an ended terminal calls `open_terminal(None)` (`main.rs:15127-15143`), which always mints a fresh UUID tab (`main.rs:12854-12880`); oracle uses `replaceTab: true` (`terminal.tsx:31-34`, `53-64`).
6. **TBLR-D6 residual static:** missing-terminal empty state is absent in GPUI `main.rs`; issues become bottom error text (`main.rs:15244-15258`) rather than the oracle centered empty state with New terminal (`terminal.tsx:36-45`). The generic implementation in `rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:263-302` remains unwired.
7. **TBLR-D7 residual static:** Agent-terminal roster removal directly removes layout/view/presentation entries (`main.rs:13421-13429`) without invoking `TerminalPresentation::unmount` or service close cleanup; oracle routes roster disappearance through `closeIn` and the registered close handler.

No new defects beyond the fleet40 overlap are reported in this lane.

## Exact commands run

Representative commands (full probe logic is in the preserved scripts):

```sh
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet42-central7ee3-b024858/terminal-basic-lifecycle-residual
shasum -a 256 /Users/devin/dsh-fleet42-runtime/dsh /Users/devin/dsh-fleet42-runtime/dsh-gpui
stat -f '%N mtime=%Sm size=%z' -t '%Y-%m-%dT%H:%M:%SZ' /Users/devin/dsh-fleet42-runtime/dsh /Users/devin/dsh-fleet42-runtime/dsh-gpui
git -C /Users/devin/repos/deepseek-harness-gpui log -1 --format='%H %cI %s' b024858aee29f794a675b88dd5b05c44c17287db
git -C /Users/devin/repos/deepseek-harness-gpui show b024858aee29f794a675b88dd5b05c44c17287db:<path>
git -C /Users/devin/repos/deepseek-harness log -1 --format='%H %cI %s' HEAD
mkdir /tmp/dsh42-runtime-lock
python3 .../terminal-basic-lifecycle-residual/host_supervisor.py
python3 .../terminal-basic-lifecycle-residual/drive_terminal_basic.py
python3 .../terminal-basic-lifecycle-residual/probe_lifecycle.py main
python3 .../terminal-basic-lifecycle-residual/host_supervisor.py   # restart host
python3 .../terminal-basic-lifecycle-residual/probe_lifecycle.py postrestart
kill 66126
rm -rf /tmp/dsh42-terminal-lifecycle-host
rm -f /tmp/dsh42-runtime-lock/owner && rmdir /tmp/dsh42-runtime-lock
python3 -m json.tool result.json
```

## Artifact hygiene and cleanup

Artifact contents are small text/JSON/source excerpts and scripts only. No binaries, `node_modules`, isolated-home payload caches, extraction trees, target directories, or large runtime state were copied. `/tmp/dsh42-terminal-lifecycle-host` was deleted. `ps` after cleanup showed no host/supervisor process belonging to this lane. This lane removed its lock ownership at `04:50:08Z`; another lane legitimately acquired `/tmp/dsh42-runtime-lock` afterward, so the directory may exist in later checks.
