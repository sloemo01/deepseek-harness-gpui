# fleet55 memory-base-light evidence
Candidate commit: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
Runtime binary build time: `2026-11-29T12:16:25.255056+00:00`  
Launch time: `2026-11-29T12:20:13Z`  
Backend ready: `True` at `2026-11-29T12:20:32Z`  
Status: **FAIL**

## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
| dsh | df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b | 2026-11-29T12:16:25.071842+00:00 | True |
| dsh-gpui | 4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a | 2026-11-29T12:16:25.150272+00:00 | True |

## Exact RSS samples and timestamps

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
| startup peak | 2026-11-29T12:20:25Z elapsed=11337ms total=972.6 MiB shell=83.1 MiB descendants=889.5 MiB processes=4 |
| quiescent first | 2026-11-29T12:20:47Z elapsed=34062ms total=371.2 MiB shell=95.3 MiB descendants=275.9 MiB processes=3 |
| quiescent last | 2026-11-29T12:21:16Z elapsed=62680ms total=371.2 MiB shell=95.3 MiB descendants=275.9 MiB processes=3 |
| quiescent peak | 2026-11-29T12:20:47Z elapsed=34062ms total=371.2 MiB shell=95.3 MiB descendants=275.9 MiB processes=3 |
| light-use peak | 2026-11-29T12:21:21Z elapsed=67799ms total=371.6 MiB shell=95.7 MiB descendants=275.9 MiB processes=3 |
| light-use final | 2026-11-29T12:21:47Z elapsed=93920ms total=371.6 MiB shell=95.7 MiB descendants=275.9 MiB processes=3 |

Timing events (UTC): `{"gate_finished": "2026-11-29T12:21:50Z", "isolated_profile_removed": "2026-11-29T12:21:56Z", "light_use_composer_screenshot": "2026-11-29T12:21:22Z", "light_use_driving_start": "2026-11-29T12:21:16Z", "light_use_end_screenshot": "2026-11-29T12:21:27Z", "lock_acquired": "2026-11-29T12:20:13Z", "lock_released_by_lane": "2026-11-29T12:21:56Z"}`

Startup-peak process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 59454 | 59448 | 83.1 | dsh-gpui | /Users/devin/dsh-fleet55-runtime/dsh-gpui |
| 59473 | 59454 | 15.2 | dsh | /Users/devin/dsh-fleet55-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh55-memlight-profile/home/.dsh/profiles/desktop |
| 59481 | 59473 | 204.2 | node | node /tmp/dsh55-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.mjs /tmp/dsh55-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.confi |
| 59862 | 59481 | 670.0 | npm | npm install zod@4.6.6 @js-temporal/polyfill@0.5.1 rrule@2.8.1 mime-types@3.0.2 @vscode/ripgrep@1.18.0 compression@1.8.2 ipaddr.js@2.5.0 negotiator@1.1.0 node-addon-require-builtin@0.1.10 yam |

Quiescent-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 59454 | 59448 | 95.3 | dsh-gpui | /Users/devin/dsh-fleet55-runtime/dsh-gpui |
| 59473 | 59454 | 70.1 | dsh | /Users/devin/dsh-fleet55-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh55-memlight-profile/home/.dsh/profiles/desktop |
| 61204 | 59473 | 205.8 | node | node --import /tmp/dsh55-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:readline';\012import { EventEmitter  |

Light-use-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 59454 | 59448 | 95.7 | dsh-gpui | /Users/devin/dsh-fleet55-runtime/dsh-gpui |
| 59473 | 59454 | 70.2 | dsh | /Users/devin/dsh-fleet55-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh55-memlight-profile/home/.dsh/profiles/desktop |
| 61204 | 59473 | 205.8 | node | node --import /tmp/dsh55-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:readline';\012import { EventEmitter  |

## Pass/fail matrix

| check | result | detail |
|---|---|---|
| binaries_exist_and_match_manifest | PASS | sha256 exact match for both runtime binaries and manifest candidate commit exact |
| backend_ready | PASS | desktop backend log contained backend Ready |
| boot_startup_peak_under_150mib | FAIL | startup peak 972.6 MiB at 2026-11-29T12:20:25Z (11337ms) vs 150 MiB budget |
| whole_app_rss_base_under_150mib | FAIL | quiescent final 371.2 MiB and quiescent peak 371.2 MiB vs 150 MiB budget; breakdown {'dsh-gpui': 95.3, 'dsh-host': 70.1, 'node-worker': 205.8} |
| whole_app_rss_light_use_under_150mib | FAIL | light-use peak 371.6 MiB vs 150 MiB budget; final 371.6 MiB |
| quiescent_growth_under_16mib | PASS | 0.0 MiB growth from first to last quiescent sample |
| process_tree_cleanup | PASS | 0 remaining processes after SIGTERM teardown |
| no_legacy_npm_payload_boot_work | FAIL | npm/materializer evidence rows=26; legacy_payload_kib=737448 |

## fleet45 defect classification

| fleet45 defect | classification | reason |
|---|---|---|
| MEM-BASE-1 | residual | same 150 MiB whole-process-tree failure is directly measured at exact 973e2052 candidate |
| MEM-BASE-2 | residual | runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists |

fleet45 baseline: startup peak `910.5` MiB, quiescent final `313.6` MiB, light-use peak `314.0` MiB. fleet45/fleet54 artifacts were stale comparative input only; verdicts here come from exact 973e2052 runtime/source evidence in this directory.

## fleet54 immediate-baseline comparison

| fleet54 defect | classification | change | exact comparison |
|---|---|---|---|
| MEM-BASE-1 | residual | changed magnitude, still failing | startup peak 977.7→972.6 MiB; quiescent final 364.3→371.2 MiB; light-use peak 364.7→371.6 MiB at exact 973e2052 |
| MEM-BASE-2 | residual | same materialization path and payload; process evidence rows increased | npm/materializer rows 24→26; legacy payload remains 737448 KiB and implementation files are byte-identical |

## Defects

- **MEM-BASE-1** (P1, residual): Fresh-boot base/light-use process-tree RSS remains above the 150 MiB budget (startup peak 972.6 MiB, quiescent final 371.2 MiB, light-use peak 371.6 MiB)
  - Evidence: analysis.json startup_peak/quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps
  - Reproduction: Run lock-runner.py (or acquire-and-run.sh). It serializes /tmp/dsh55-runtime-lock, launches /Users/devin/dsh-fleet55-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh-central-baea, drives light use, then samples external process-tree RSS with memory_gate.py.
  - fleet45 comparison: fleet45 startup peak 910.5 MiB, quiescent final 313.6 MiB, light peak 314.0 MiB; 973e2052 startup peak 972.6 MiB, quiescent final 371.2 MiB, light peak 371.6 MiB. 973e2052 steady breakdown {'dsh-gpui': 95.3, 'dsh-host': 70.1, 'node-worker': 205.8}.

- **MEM-BASE-2** (P1, residual): Fresh-profile boot still performs legacy JavaScript payload/runtime Node/npm work (startup peak 972.6 MiB at 2026-11-29T12:20:25Z / 11337ms; legacy payload 737448 KiB; npm/materializer evidence rows 26)
  - Evidence: analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts
  - Reproduction: Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.
  - fleet45 comparison: fleet45 startup peak 910.5 MiB, npm evidence rows 11, legacy payload 737448 KiB; 973e2052 startup peak 972.6 MiB, npm/materializer evidence rows 26, legacy payload 737448 KiB. Exact candidate source still materializes legacy payload through Node/PATH npm.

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

No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark exists (oracle-search.txt). Mechanical oracle comparison used packaging/runtime contracts: apps/desktop/README.md lines 110,125,126-127 require independent/bundled runtimes, no system Node/pnpm dependency, complete production dependency tree, and exclusive executable package-state ownership. Exact candidate rust/apps/cli/src/profile_resolution.rs lines 24-41 collect admitted legacy entries and invoke materialize_legacy_payload during profile boot; lines 275-316 default legacy payload materialization to PATH node; lines 65-73 construct/register the Node bridge and RuntimeLegacyResolver; rust/apps/cli/src/legacy-payload-materializer.mjs lines 136-147 and 383-389 invoke PATH/default npm. The two implementation files are byte-identical to the immediate fleet54 baseline 4e9cc501 by git diff --quiet. Post-fleet54 permission/browser/model-provider/native-manager changes did not remove this Node bridge/materialization path. Memory target is exact candidate rust/migration/validation/memory-rss-harness/src/lib.rs lines 1-7 and 17-18 plus validation README lines 30-37: 150 MiB total RSS and 16 MiB quiescent growth using complete process-tree ps sampling.

## Commands, screenshots, serialization, and interference

Automated hover-grid, click, and typing events were delivered during the light-use window. The two screenshots are byte-identical and show the Preview Notice modal still foregrounded, so composer text insertion/deeper UI activation is not confirmed; interaction depth is limited to focus/navigation/input-event delivery rather than an agent run. Base/startup/light-use process-tree RSS is measured independently of model/API availability and exceeds budget by more than twofold even without deeper composer activation.

Exact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. Runtime serialization used /tmp/dsh55-runtime-lock. Before this lane launched, the preexisting lock owner pid 40072 was absent while its owner file remained; the orphaned lock directory was reclaimed after that liveness check, not stolen from a live lane. This lane then acquired the lock before launching its measured process; owner/pid was written inside and the lock was released only after memory_gate.py terminated the owned process tree. pre-existing-dsh-processes.txt records processes visible before launch. Measurement sums only descendants of this lane shell_pid; foreign fleet processes outside that tree are not counted. Lock wait/acquire/release timestamps are in lock-wait.log and timestamps.log. Measured shell pid: `59454`.
