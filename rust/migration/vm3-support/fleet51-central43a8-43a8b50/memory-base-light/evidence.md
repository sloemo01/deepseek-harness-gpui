# fleet51 memory-base-light evidence

Lane: `memory-base-light`  
Candidate commit: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`  
Runtime binary build time: `2026-11-29T09:24:01.185045+00:00`  
Launch time: `2026-11-29T09:33:22.046314Z`  
Backend ready: `2026-11-29T09:33:36.576526Z`  
Status: **FAIL**

## Verdict

Fresh-boot settled process-tree RSS was **361.594 MiB** and light-use process-tree RSS was **373.281 MiB final / 373.281 MiB window peak**, versus a **150 MiB** budget. The startup transient peak was **947.172 MiB**. Both fleet45 memory defects remain **residual**.

## Binary/runtime freshness

| binary | sha256 | mtime UTC | manifest match |
|---|---|---|---|
| dsh | `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3` | `2026-11-29T09:24:01.009701Z` | yes |
| dsh-gpui | `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67` | `2026-11-29T09:24:01.073174Z` | yes |

Manifest `candidate_commit` was exact; `build-manifest.json` is copied here. Runtime source worktree `/Users/devin/dsh-central-baea` was verified at HEAD `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` with zero status lines (`source-worktree-verification.txt`). Lock `/tmp/dsh51-runtime-lock` was acquired at `2026-11-29T09:33:22.045708Z` after a 21.995 s wait, owner/pid was written, and it was released only after process-tree teardown and temp-profile deletion at `2026-11-29T09:34:01.453226Z`.

## Exact RSS samples and timestamps

| point | timestamp UTC | total RSS | processes |
|---|---|---:|---:|
| startup peak | 2026-11-29T09:33:30.110269Z | 947.172 MiB | 4 |
| fresh-boot base settled | 2026-11-29T09:33:49.965606Z | 361.594 MiB | 3 |
| light-use settled | 2026-11-29T09:33:58.391772Z | 373.281 MiB | 3 |

Base measurement window (after backend Ready plus 3 s warmup):

| index | timestamp UTC | total RSS MiB | process count |
|---:|---|---:|---:|
| 0 | 2026-11-29T09:33:39.610476Z | 361.422 | 3 |
| 1 | 2026-11-29T09:33:40.645997Z | 361.469 | 3 |
| 2 | 2026-11-29T09:33:41.677779Z | 361.484 | 3 |
| 3 | 2026-11-29T09:33:42.714107Z | 361.5 | 3 |
| 4 | 2026-11-29T09:33:43.748225Z | 361.516 | 3 |
| 5 | 2026-11-29T09:33:44.779184Z | 361.516 | 3 |
| 6 | 2026-11-29T09:33:45.816982Z | 361.547 | 3 |
| 7 | 2026-11-29T09:33:46.861582Z | 361.562 | 3 |
| 8 | 2026-11-29T09:33:47.897228Z | 361.578 | 3 |
| 9 | 2026-11-29T09:33:48.937133Z | 361.578 | 3 |
| 10 | 2026-11-29T09:33:49.965606Z | 361.594 | 3 |

Light-use measurement window:

| index | timestamp UTC | total RSS MiB | process count |
|---:|---|---:|---:|
| 0 | 2026-11-29T09:33:53.200979Z | 373.266 | 3 |
| 1 | 2026-11-29T09:33:54.239882Z | 373.266 | 3 |
| 2 | 2026-11-29T09:33:55.278382Z | 373.281 | 3 |
| 3 | 2026-11-29T09:33:56.311463Z | 373.281 | 3 |
| 4 | 2026-11-29T09:33:57.346385Z | 373.281 | 3 |
| 5 | 2026-11-29T09:33:58.391772Z | 373.281 | 3 |

Startup-peak process rows:

| pid | ppid | RSS MiB | class | command excerpt |
|---|---:|---:|---|---|
| 64300 | 59795 | 83.3 | dsh-gpui | `/Users/devin/dsh-fleet51-runtime/dsh-gpui` |
| 64322 | 64300 | 14.9 | dsh-host | `/Users/devin/dsh-fleet51-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh51-memory-base-light-profile-hxy41k5m/home/.dsh/profiles/desktop` |
| 64329 | 64322 | 203.8 | node-materializer | `node /tmp/dsh51-memory-base-light-profile-hxy41k5m/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.mjs /tmp/dsh51-memory-base-light-profile-hxy41k5m/home/.dsh` |
| 64559 | 64329 | 645.2 | npm-install | `npm install zod@4.6.6 @js-temporal/polyfill@0.5.1 rrule@2.8.1 mime-types@3.0.2 @vscode/ripgrep@1.18.0 compression@1.8.2 ipaddr.js@2.5.0 negotiator@1.1.0 node-addon-requir` |

Fresh-boot base process rows:

| pid | ppid | RSS MiB | class | command excerpt |
|---|---:|---:|---|---|
| 64300 | 59795 | 92.8 | dsh-gpui | `/Users/devin/dsh-fleet51-runtime/dsh-gpui` |
| 64322 | 64300 | 62.8 | dsh-host | `/Users/devin/dsh-fleet51-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh51-memory-base-light-profile-hxy41k5m/home/.dsh/profiles/desktop` |
| 65922 | 64322 | 206.0 | node-worker | `node --experimental-loader /tmp/dsh51-memory-base-light-profile-hxy41k5m/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterfac` |

Light-use process rows:

| pid | ppid | RSS MiB | class | command excerpt |
|---|---:|---:|---|---|
| 64300 | 59795 | 104.4 | dsh-gpui | `/Users/devin/dsh-fleet51-runtime/dsh-gpui` |
| 64322 | 64300 | 62.8 | dsh-host | `/Users/devin/dsh-fleet51-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh51-memory-base-light-profile-hxy41k5m/home/.dsh/profiles/desktop` |
| 65922 | 64322 | 206.0 | node-worker | `node --experimental-loader /tmp/dsh51-memory-base-light-profile-hxy41k5m/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterfac` |

## Light-use interaction evidence

- Window metrics: `160,190,1280,820`.
- `activate-window`, two `Cmd-B` events, composer-coordinate click, and draft typing all returned success in `result.raw.json`.
- Screenshot `light-use-screen.png` captured at `2026-11-29T09:33:58.486325Z`, sha256 `b3df52cffaaacf9c2385fb9fd2330d511f34702e902599625209c55e03339521`.
- The screenshot still shows the Preview Notice modal and the macOS menu bar did not prove app focus, so composer-targeted typing is not proven. The base failure is independent of that limitation; `dsh-gpui` RSS still rose from 92.8 MiB at base to 104.4 MiB after the injected light-use window.

## Pass/fail matrix

| check | result | detail |
|---|---|---|
| binaries_exist_and_match_manifest | PASS | sha256 exact match for both fleet51 runtime binaries; manifest candidate_commit exact |
| backend_ready | PASS | backend Ready observed in app.stdout-stderr.log at 2026-11-29T09:33:36.576526Z |
| fresh_boot_base_process_tree_rss_under_150mib | FAIL | settled base 361.594 MiB at 2026-11-29T09:33:49.965606Z vs 150 MiB budget; breakdown {'dsh-gpui': 92.75, 'dsh-host': 62.844, 'node-worker': 206.0} |
| light_use_process_tree_rss_under_150mib | FAIL | light-use final 373.281 MiB and window peak 373.281 MiB at/around 2026-11-29T09:33:58.391772Z vs 150 MiB budget; breakdown {'dsh-gpui': 104.438, 'dsh-host': 62.844, 'node-worker': 206.0} |
| startup_transient_peak_under_150mib | FAIL | startup peak 947.172 MiB at 2026-11-29T09:33:30.110269Z with node materializer plus npm install descendants |
| process_tree_cleanup | PASS | measured root exited with SIGTERM returncode -15; measured pids absent after teardown; isolated profile temp root removed |

## Defects and fleet45 classification

- **MEM-BASE-1** (P1, residual): Fresh-boot base and light-use process-tree RSS exceed the 150 MiB whole-app budget
  - Evidence: base 361.594 MiB at 2026-11-29T09:33:49.965606Z; light-use final 373.281 MiB / window peak 373.281 MiB at 2026-11-29T09:33:58.391772Z
  - fleet45 comparison: fleet45 base/quiescent final 313.6 MiB and light-use peak 314.0 MiB; candidate 43a8b500 is worse at 361.594/373.281 MiB, so the defect is residual rather than fixed
  - Reproduction: python3 measure_memory.py (waits for /tmp/dsh51-runtime-lock, verifies manifest hashes, launches /Users/devin/dsh-fleet51-runtime/dsh-gpui with isolated HOME/DSH_HOME/DSH_DESKTOP_INSTANCE_DIR and exact host, samples process-tree RSS using ps)
- **MEM-BASE-2** (P1, residual): Fresh-profile boot still materializes legacy JavaScript payload through Node/npm and leaves a large resident Node compatibility worker
  - Evidence: startup peak 947.172 MiB at 2026-11-29T09:33:30.110269Z; materializer 203.8 MiB plus npm install 645.2 MiB in peak rows; settled node-worker 206.0 MiB of the 361.594 MiB base
  - fleet45 comparison: fleet45 startup peak 910.5 MiB and resident node worker about 172.5 MiB; candidate 43a8b500 startup peak 947.172 MiB and resident node worker 206.0 MiB, so residual/worse
  - Reproduction: Use a fresh isolated HOME as measure_memory.py does; inspect boot_poll_samples in result.raw.json for legacy-payload-materializer.mjs and npm install process rows, then inspect settled samples for legacy-runtime-resolution-loader node worker

## Oracle and exact-source comparison

- Numeric contract: exact candidate `rust/migration/validation/memory-rss-harness/src/lib.rs:3-7` defines the whole-app process-tree RSS product budget; lines 17-18 set `DEFAULT_TOTAL_RSS_BUDGET_MIB=150.0` and growth budget 16 MiB; lines 289-291 define shell launch, Host startup, initialization, idle settling, then teardown. `rust/migration/validation/README.md:30-36` requires real `dsh-gpui`/`dsh`, complete process-tree `ps`, and 150 MiB base/light-use enforcement.
- Candidate Node/payload path: exact candidate `rust/apps/dsh/src/runtime_boot.rs:386-431` writes and runs `legacy-payload-materializer.mjs` using `node` (default PATH node at lines 423-427); lines 1057-1101 materialize payload, write the resolution loader, and construct `NodeJsBridge`. Exact candidate `rust/crates/cordis/src/js_bridge/node_worker.rs:54-70` defaults `node_bin` to `node`; lines 185-204 spawn the resident worker.
- Memory-control absence: `memory-control-absence.txt` mechanically records no `worker_idle_timeout`, no `retire_metadata_worker`, and no `NODE_OPTIONS`/`max-old-space` in the exact candidate runtime/js bridge paths.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:110,116,125-127` states bundled runtime/no system Node and exclusive desktop profile ownership expectations. No TypeScript oracle RSS benchmark was found; the numeric memory oracle is the candidate's own memory-rss harness contract.
- Mechanical diff: `mechanical-diff.txt` shows memory-relevant runtime/materializer/harness/launch/layout/js-bridge files byte-identical to fleet50 `2af33fae`; `mechanical-diff-fleet45.txt` shows changes from fleet45, but runtime evidence proves those changes did not fix either failure mode.

## Commands, files, cleanup

Exact commands are in `exact-commands.txt`; raw machine samples are `result.raw.json`; summarized machine output is `result.json`; app output is `app.stdout-stderr.log`; static excerpts are `static-source-excerpts.txt`, `launch-layout-excerpts.txt`, `node-worker-excerpt.txt`, and `ts-oracle-excerpt.txt`. Temporary profile `/tmp/dsh51-memory-base-light-profile-hxy41k5m` was removed. Measured pids 64300, 64322, 65922, 64329, and 64559 were absent after teardown.

Timing events:

- `2026-11-29T09:33:22.045708Z` runtime_lock_acquired
- `2026-11-29T09:33:22.046314Z` process_launched
- `2026-11-29T09:33:36.576526Z` backend_ready_log_observed
- `2026-11-29T09:33:49.965655Z` light_use_started
- `2026-11-29T09:33:58.486325Z` screenshot_captured
- `2026-11-29T09:33:58.486384Z` measurement_complete
- `2026-11-29T09:33:58.486387Z` teardown_started
- `2026-11-29T09:33:58.640995Z` teardown_finished
- `2026-11-29T09:34:01.453088Z` profile_cleanup_removed_temp_state
- `2026-11-29T09:34:01.453226Z` runtime_lock_released
