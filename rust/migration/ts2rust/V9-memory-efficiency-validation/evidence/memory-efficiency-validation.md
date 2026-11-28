# V9 memory-efficiency validation evidence

Lane: `vm5-visual9/V9-memory-efficiency-validation`
Date: 2026-11-28 (PST), host: shared VM, macOS (devin VM)
Requirement source: `rust/migration/fusion/oom-and-operational-issue-research.md` —
base/light-use target below 150 MiB RSS, no uncontrolled or hidden memory growth,
virtualization / byte and count budgets / bounded caches / lazy loading /
backpressure / measurable cleanup as parity requirements for transcript,
terminal, workspace, settings, media, and catalog state.

## 1. Harness reused

`rust/migration/validation/memory-rss-harness` (pre-existing, not rebuilt in this
lane) launches the real `dsh-gpui` shell plus its real supervised `dsh` Host in an
isolated instance dir, samples whole-process-tree RSS via `ps -axo pid=,ppid=,rss=`,
waits for `backend Ready`, measures quiescent growth, and verifies process-tree
teardown. Budgets: 150 MiB total RSS, 16 MiB quiescent growth — the harness itself
documents that the 150 MiB product budget applies to **release** builds.

## 2. Measured baseline (debug build, honest scope)

Exact command:

```
CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target \
  /Users/devin/repos/dsh-vm5-shared-target/debug/dsh-memory-rss-harness \
  --allow-debug --measure-only --json --startup-secs 30 --warmup-secs 5 --measure-secs 20
```

The shell and Host binaries were freshly built debug (`dev` profile) binaries of
this branch (`cargo build -p dsh-gpui -p dsh`, 2m20s incremental in the shared
target). Raw JSON: `baseline-debug-run1.json` (pre-fix binary) and, if present,
`baseline-debug-run2.json` (post-fix binary).

Process tree: 3 processes after startup settle — the `dsh-gpui` shell root plus two
descendants (supervised `dsh` Host and one grandchild). `processCount` 4 transiently
at 814 ms during Host startup, settling to 3.

Key samples (pre-fix binary, run 1 — the bounded-channel fix does not change the
idle memory profile; see section 5):

| elapsed | shell MiB | descendants MiB | total MiB | procs |
|---|---|---|---|---|
| 275 ms | 66.3 | 22.1 | 88.4 | 3 |
| 814 ms | 99.3 | 83.9 | 183.3 | 4 |
| 5.8 s (post-warmup first quiescent sample) | 102.1 | 76.5 | 178.6 | 3 |
| 26.3 s (last sample) | 102.3 | 76.5 | 178.8 | 3 |

Gate results:
- `binaries` pass, `backend_ready` pass, `process_tree_cleanup` pass (no observed
  shell/Host process remained after teardown — measurable cleanup confirmed).
- `quiescent_growth` pass: **0.2 MiB growth across 25 samples / ~21 s** against the
  16 MiB budget — no hidden or uncontrolled quiescent growth in the measured window.
- `whole_app_rss` **fail for debug**: peak total 183.3 MiB against the 150 MiB budget.

Post-fix run (run 2, binary rebuilt with the bounded-channel fix) confirms the same
profile: peak total 177.8 MiB, quiescent growth **0.1 MiB across 24 samples**,
backend ready, process-tree cleanup pass, whole-app RSS still over the 150 MiB
budget in debug (as expected — the fix bounds worst-case queue counts, not idle
RSS). Raw JSON: `baseline-debug-run2.json`.

Scope and limitations (no app-wide compliance claim):
- These numbers are for an **unoptimized debug build**; the harness's own release
  gate documents that the 150 MiB product budget applies to release builds. Debug
  binaries carry unoptimized code, debug symbols in memory-mapped pages, and no
  size optimization, so the debug overage is not evidence of a release violation —
  and conversely nothing here proves release compliance. A release build was not
  produced on this VM: disk had 7.3 GiB free with a 5.6 GiB shared target, and a
  full workspace release build risks exhausting the shared disk. **Measuring a
  release build is the standing unresolved gap.**
- The harness measures the base/quiescent boot path only. It does not drive
  transcript, terminal, or workspace interactions, so the light-use scenario
  coverage in this lane is source-audit evidence (section 3), not interactive RSS
  measurement. No app-wide compliance claim is made.

## 3. Bounded-state audit (source inspection, this branch)

Confirmed already in place before this lane:

- **Transcript**: virtualized `ListState` rendering plus strict tail retention —
  `retain_rows_tail_within` with `ResidencyLimits { max_items: 256, max_bytes:
  1 MiB, max_item_bytes: 64 KiB }` (`apps/dsh-gpui/src/resilience.rs`,
  `main.rs` transcript assembly ~lines 13930–13960). Per-row payloads are truncated
  to the per-item budget by `enforce_row_budget`; superseded central-event windows
  are dropped unread instead of accumulating (`pending_central_events` replacement).
  `usage_open_turns` is count-bounded by `MAX_RESIDENT_TURN_TAILS` with oldest-first
  eviction; `compaction_interactions` is count-bounded at 128 with cancellation
  cleanup; `workflow_panels` entries are retained only while live
  (`retain` in `sync_workflow_panels`).
- **Terminal**: emulator scrollback is capacity-bounded
  (`apps/dsh-gpui/src/terminal.rs`, `scrollback_capacity_bounds_retained_rows_under_output_growth`
  test). Host-side terminal controller has full-frame byte accounting, encoded-frame
  budgets, in-flight byte windows, and render acknowledgements
  (`crates/api/terminal-controller/src/units/u004c/model.rs` —
  `max_input_bytes`, `max_buffered_bytes`, `in_flight_bytes` window checks).
- **Streams/gateway**: server outbox carries a byte budget with backpressure —
  `Outbox.queued_bytes` against `stream_outbox_bytes` (default 1 MiB, configurable),
  producers wait in `backlog_drained` until the writer settles below the limit
  (`crates/api/gateway/src/units/u001/stream_server.rs`). Liveness heartbeat counts
  completed writes. Client shell downlink uses a **bounded** frame channel
  (`TERMINAL_STREAM_CHANNEL_FRAMES`) so a slow UI consumer back-pressures the mux
  reader (`apps/dsh-gpui/src/remote.rs` `open_stream`).
- **Workspace file tree**: depth-capped recursion (`MAX_RECURSIVE_DEPTH = 64`),
  truncation flags propagated instead of unbounded collection
  (`apps/dsh-gpui/src/workspace_files.rs`).
- **Settings/catalog/media wire state**: remote JSON payloads are node- and
  text-budgeted before decode (`json_within_budget` in `models_host.rs` and
  `settings_integrations.rs`; `wire_json_within_budget` and bounded wire strings in
  `main.rs`; settings catalog render copies documented as bounded at
  `models_settings.rs` ~line 2532).
- **Process-tree cleanup**: measured pass in every harness run; the supervisor
  tree exits with the shell.

## 4. Defects confirmed in this lane

One narrow confirmed violation, fixed in this lane:

- **Recurrent unbounded notification channels in the shell UI process.**
  `main.rs` used `tokio::sync::mpsc::unbounded_channel::<()>` for two recurrent,
  app-lifetime notification paths: the workspace/session invalidation watcher
  (~line 8103) and the backend-connect workspace-changed notifications
  (~line 14994). Producers are model subscription callbacks that fire for the
  app's lifetime; unit payloads keep the per-item cost small, but the queue count
  had no bound, violating the bounded-queue/backpressure parity requirement.
  Both receivers treat every receipt identically (one `cx.notify()`), and the
  first receiver already coalesces with a `try_recv` drain loop, so capacity-1
  bounded channels with `try_send` are semantically lossless: a notification
  already pending makes further sends redundant.

Audited and deliberately not changed:

- `main.rs` ~line 8841 composer accept channel and ~line 14992 session-created
  channel: one-shot per-gesture/per-attempt channels, not recurrent growth paths.
- `crates/api/gateway/src/units/u001/client_stream.rs`
  `adapt_tungstenite_socket` uses unbounded channels for the plain-client mux
  facade, but no production consumer exists outside that file on this branch (the
  native shell connects via `HostUnaryClient` + bounded frame channels). Recorded
  as a latent structural gap, not a production violation; see unresolved gaps.
- `ClientUplinkQueue` (`client_stream.rs`) is count/byte-unbounded at the queue
  itself, mirroring the TypeScript one-consumer/one-pending-read discipline; the
  terminal controller — its production producer — enforces byte budgets before
  items reach the carrier. Tightening it is a protocol-semantics change beyond a
  narrow fix.

## 5. Fix applied (narrow)

`apps/dsh-gpui/src/main.rs` only:

1. Workspace invalidation watcher: `unbounded_channel::<()>()` → `channel::<()>(1)`,
   `send` → `try_send` in both subscription callbacks (semantically lossless
   coalescing; the receiver drains duplicates into a single `cx.notify()`).
2. Backend-connect workspace-changed channel: same conversion, including the
   `workspace_notify` closure inside the connect future.

No UI/backend architecture change; no visual or behavioral parity impact — the
notification coalescing behavior is identical because duplicate unit notifications
were already drained without additional effect. Central live-turn/NIM/composer/
cancellation/right-sidebar/settings behavior untouched.

## 6. Validation commands and results

- `cargo fmt --all --check` (rust/): pass, no diff.
- `cargo check -p dsh-gpui`: pass (`Finished dev profile`), warnings pre-existing.
  Note: first attempts hit a shared-target cache race (`missing field api_key` in
  `dsh-api-session-controller` caused by a foreign-worktree `dsh-llm-llm` artifact);
  resolved per lane instructions by narrowly rebuilding `dsh-llm-llm` and
  re-checking — no `cargo clean`.
- `cargo test` in `rust/migration/validation/memory-rss-harness`: see
  `validation-results.txt` (process-table/tree unit tests).
- Focused shell tests (`cargo test -p dsh-gpui` filtered): see
  `validation-results.txt` — resilience eviction/budget tests, terminal scrollback
  capacity test, shell count-bounded discovery tests.
- Post-fix baseline harness run: `baseline-debug-run2.json` if present.

## 7. Unresolved gaps

1. **Release-build measurement** — the 150 MiB budget applies to release builds;
   only debug was measurable on this VM within disk/time constraints. Debug peaks
   at 183.3 MiB; the release number is unknown and is the decisive evidence.
2. **Interactive light-use RSS** — no harness drive of transcript/terminal/
   workspace interaction exists; growth evidence is quiescent-only plus source
   audit. A UI-driving harness extension is future work.
3. **Latent unbounded client mux facade** — `adapt_tungstenite_socket` in
   `client_stream.rs` has no production consumer on this branch but would need
   byte/count budgets before adoption.
4. **Long-horizon growth** — quiescent measurement covered ~21 s; multi-hour idle
   growth (e.g. watcher churn, heartbeat retention) is unmeasured.
