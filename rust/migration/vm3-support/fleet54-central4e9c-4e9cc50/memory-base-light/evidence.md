# fleet54 memory-base-light evidence
Candidate commit: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
Runtime binary build time: `2026-11-29T11:33:17.537254+00:00`  
Launch time: `2026-11-29T11:39:09Z`  
Backend ready: `True` at `2026-11-29T11:39:25Z`  
Status: **FAIL**

## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
| dsh | 694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58 | 2026-11-29T11:33:17.313430+00:00 | True |
| dsh-gpui | 571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0 | 2026-11-29T11:33:17.409582+00:00 | True |

## Exact RSS samples and timestamps

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
| startup peak | 2026-11-29T11:39:19Z elapsed=10301ms total=977.7 MiB shell=82.7 MiB descendants=895.0 MiB processes=4 |
| quiescent first | 2026-11-29T11:39:43Z elapsed=33944ms total=364.2 MiB shell=92.5 MiB descendants=271.7 MiB processes=3 |
| quiescent last | 2026-11-29T11:40:11Z elapsed=62470ms total=364.3 MiB shell=92.6 MiB descendants=271.7 MiB processes=3 |
| quiescent peak | 2026-11-29T11:39:51Z elapsed=42094ms total=364.3 MiB shell=92.6 MiB descendants=271.7 MiB processes=3 |
| light-use peak | 2026-11-29T11:40:16Z elapsed=67574ms total=364.7 MiB shell=93.0 MiB descendants=271.7 MiB processes=3 |
| light-use final | 2026-11-29T11:40:42Z elapsed=93712ms total=364.7 MiB shell=93.1 MiB descendants=271.7 MiB processes=3 |

Timing events (UTC): `{"gate_finished": "2026-11-29T11:40:45Z", "isolated_profile_removed": "2026-11-29T11:40:50Z", "light_use_composer_screenshot": "2026-11-29T11:40:17Z", "light_use_driving_start": "2026-11-29T11:40:12Z", "light_use_end_screenshot": "2026-11-29T11:40:22Z", "lock_acquired": "2026-11-29T11:39:09Z", "lock_released_by_lane": "2026-11-29T11:40:50Z"}`

Startup-peak process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 20801 | 20793 | 82.7 | dsh-gpui | /Users/devin/dsh-fleet54-runtime/dsh-gpui |
| 20824 | 20801 | 14.8 | dsh | /Users/devin/dsh-fleet54-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh54-memlight-profile/home/.dsh/profiles/desktop |
| 20835 | 20824 | 203.9 | node | node /tmp/dsh54-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.mjs /tmp/dsh54-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.confi |
| 21256 | 20835 | 676.2 | npm | npm install zod@4.6.6 @js-temporal/polyfill@0.5.1 rrule@2.8.1 mime-types@3.0.2 @vscode/ripgrep@1.18.0 compression@1.8.2 ipaddr.js@2.5.0 negotiator@1.1.0 node-addon-require-builtin@0.1.10 yam |

Quiescent-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 20801 | 20793 | 92.6 | dsh-gpui | /Users/devin/dsh-fleet54-runtime/dsh-gpui |
| 20824 | 20801 | 67.1 | dsh | /Users/devin/dsh-fleet54-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh54-memlight-profile/home/.dsh/profiles/desktop |
| 24478 | 20824 | 204.5 | node | node --import /tmp/dsh54-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:readline';\012import { EventEmitter  |

Light-use-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 20801 | 20793 | 93.1 | dsh-gpui | /Users/devin/dsh-fleet54-runtime/dsh-gpui |
| 20824 | 20801 | 67.1 | dsh | /Users/devin/dsh-fleet54-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh54-memlight-profile/home/.dsh/profiles/desktop |
| 24478 | 20824 | 204.5 | node | node --import /tmp/dsh54-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:readline';\012import { EventEmitter  |

## Pass/fail matrix

| check | result | detail |
|---|---|---|
| binaries_exist_and_match_manifest | PASS | sha256 exact match for both runtime binaries and manifest candidate commit exact |
| backend_ready | PASS | desktop backend log contained backend Ready |
| boot_startup_peak_under_150mib | FAIL | startup peak 977.7 MiB at 2026-11-29T11:39:19Z (10301ms) vs 150 MiB budget |
| whole_app_rss_base_under_150mib | FAIL | quiescent final 364.3 MiB and quiescent peak 364.3 MiB vs 150 MiB budget; breakdown {'dsh-gpui': 92.6, 'dsh-host': 67.1, 'node-worker': 204.5} |
| whole_app_rss_light_use_under_150mib | FAIL | light-use peak 364.7 MiB vs 150 MiB budget; final 364.7 MiB |
| quiescent_growth_under_16mib | PASS | 0.1 MiB growth from first to last quiescent sample |
| process_tree_cleanup | PASS | 0 remaining processes after SIGTERM teardown |
| no_legacy_npm_payload_boot_work | FAIL | npm/materializer evidence rows=24; legacy_payload_kib=737448 |

## fleet45 defect classification

| fleet45 defect | classification | reason |
|---|---|---|
| MEM-BASE-1 | residual | same 150 MiB whole-process-tree failure is directly measured at exact 4e9cc501 candidate |
| MEM-BASE-2 | residual | runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists |

fleet45 baseline: startup peak `910.5` MiB, quiescent final `313.6` MiB, light-use peak `314.0` MiB. fleet45/fleet53 artifacts were stale comparative input only; verdicts here come from exact 4e9cc501 runtime/source evidence in this directory.

## fleet53 immediate-baseline comparison

| fleet53 defect | classification | change | exact comparison |
|---|---|---|---|
| MEM-BASE-1 | residual | changed magnitude, still failing | startup peak 957.6→977.7 MiB; quiescent final 370.1→364.3 MiB; light-use peak 370.4→364.7 MiB at exact 4e9cc501 |
| MEM-BASE-2 | residual | same materialization path and payload, less process evidence rows | npm/materializer rows 36→24; legacy payload remains 737448 KiB and implementation files are byte-identical |

## Defects

- **MEM-BASE-1** (P1, residual): Fresh-boot base/light-use process-tree RSS remains above the 150 MiB budget (startup peak 977.7 MiB, quiescent final 364.3 MiB, light-use peak 364.7 MiB)
  - Evidence: analysis.json startup_peak/quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps
  - Reproduction: Run lock-runner.py (or acquire-and-run.sh). It serializes /tmp/dsh54-runtime-lock, launches /Users/devin/dsh-fleet54-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh-central-baea, drives light use, then samples external process-tree RSS with memory_gate.py.
  - fleet45 comparison: fleet45 startup peak 910.5 MiB, quiescent final 313.6 MiB, light peak 314.0 MiB; 4e9cc501 startup peak 977.7 MiB, quiescent final 364.3 MiB, light peak 364.7 MiB. 4e9cc501 steady breakdown {'dsh-gpui': 92.6, 'dsh-host': 67.1, 'node-worker': 204.5}.

- **MEM-BASE-2** (P1, residual): Fresh-profile boot still performs legacy JavaScript payload/runtime Node/npm work (startup peak 977.7 MiB at 2026-11-29T11:39:19Z / 10301ms; legacy payload 737448 KiB; npm/materializer evidence rows 24)
  - Evidence: analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts
  - Reproduction: Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.
  - fleet45 comparison: fleet45 startup peak 910.5 MiB, npm evidence rows 11, legacy payload 737448 KiB; 4e9cc501 startup peak 977.7 MiB, npm/materializer evidence rows 24, legacy payload 737448 KiB. Exact candidate source still materializes legacy payload through Node/PATH npm.

## Runtime/payload footprint

`profile-size.txt` after the run (isolated profile was then removed):

```
isolated_profile_kib=1025604
dsh_home_kib=737652
legacy_payload_kib=737448
npm_cache_kib=287948
legacy_payload_files=32759

```

Payload completion report `legacy-payload-complete.json`: `{"compiledFiles": 2612, "externals": 59, "key": "0fbfbaab0731e7a9442e6a3a", "missing": 0, "packages": 614, "scannedFiles": 1306}`.

## Oracle and exact-source comparison

No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark exists (oracle-search.txt). Mechanical oracle comparison used packaging/runtime contracts: apps/desktop/README.md lines 110,125,126-127 require independent/bundled runtimes, no system Node/pnpm dependency, complete production dependency tree, and exclusive executable package-state ownership. Exact candidate rust/apps/cli/src/profile_resolution.rs lines 24-41 collect admitted legacy entries and invoke materialize_legacy_payload during profile boot; lines 275-316 default legacy payload materialization to PATH node; lines 65-73 construct/register the Node bridge and RuntimeLegacyResolver; rust/apps/cli/src/legacy-payload-materializer.mjs lines 136-147 and 383-389 invoke PATH/default npm. The two implementation files are byte-identical to fleet53 baseline 6839679c by git diff --quiet. Post-fleet53 native agent-plane sharing changed worker projections but did not remove this Node bridge/materialization path. Memory target is exact candidate rust/migration/validation/memory-rss-harness/src/lib.rs lines 1-7 and 17-18 plus validation README lines 30-37: 150 MiB total RSS and 16 MiB quiescent growth using complete process-tree ps sampling.

## Commands, screenshots, serialization, and interference

Automated hover-grid, click, and typing events were delivered during the light-use window. The two screenshots are byte-identical and show the Preview Notice modal still foregrounded, so composer text insertion/deeper UI activation is not confirmed; interaction depth is limited to focus/navigation/input-event delivery rather than an agent run. Base/startup/light-use process-tree RSS is measured independently of model/API availability and exceeds budget by more than twofold even without deeper composer activation.

Exact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. Runtime serialization used /tmp/dsh54-runtime-lock. This lane waited for any existing owner and acquired the lock before launching its measured process; owner/pid was written inside and the lock was released only after memory_gate.py terminated the owned process tree. pre-existing-dsh-processes.txt records processes visible before launch. Measurement sums only descendants of this lane shell_pid; foreign fleet processes outside that tree are not counted. Lock wait/acquire/release timestamps are in lock-wait.log and timestamps.log. Measured shell pid: `20801`.
