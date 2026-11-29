# fleet57 memory-base-light evidence
Candidate commit: `4265dcaee0524760e053106a80a1dab890e3831f`  
Runtime binary build time: `2026-11-29T13:44:49.602918+00:00`  
Launch time: `2026-11-29T13:55:57Z`  
Backend ready: `True` at `2026-11-29T13:56:15Z`  
Status: **FAIL**

## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
| dsh | 09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5 | 2026-11-29T13:44:49.457772+00:00 | True |
| dsh-gpui | 7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0 | 2026-11-29T13:44:49.500071+00:00 | True |

## Exact RSS samples and timestamps

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
| startup peak | 2026-11-29T13:56:09Z elapsed=12360ms total=972.2 MiB shell=82.8 MiB descendants=889.4 MiB processes=4 |
| quiescent first | 2026-11-29T13:56:31Z elapsed=33954ms total=377.0 MiB shell=94.4 MiB descendants=282.6 MiB processes=3 |
| quiescent last | 2026-11-29T13:56:59Z elapsed=62439ms total=377.1 MiB shell=94.5 MiB descendants=282.6 MiB processes=3 |
| quiescent peak | 2026-11-29T13:56:33Z elapsed=35986ms total=377.1 MiB shell=94.5 MiB descendants=282.6 MiB processes=3 |
| light-use peak | 2026-11-29T13:57:03Z elapsed=66007ms total=377.6 MiB shell=95.0 MiB descendants=282.6 MiB processes=3 |
| light-use final | 2026-11-29T13:57:30Z elapsed=93666ms total=377.6 MiB shell=95.0 MiB descendants=282.6 MiB processes=3 |

Timing events (UTC): `{"gate_finished": "2026-11-29T13:57:33Z", "isolated_profile_removed": "2026-11-29T13:57:39Z", "light_use_composer_screenshot": "2026-11-29T13:57:04Z", "light_use_driving_start": "2026-11-29T13:57:00Z", "light_use_end_screenshot": "2026-11-29T13:57:09Z", "lock_acquired": "2026-11-29T13:55:56Z", "lock_released_by_lane": "2026-11-29T13:57:58Z"}`

Startup-peak process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 20725 | 20722 | 82.8 | dsh-gpui | `/Users/devin/dsh-fleet57-runtime/dsh-gpui` |
| 20729 | 20725 | 15.1 | dsh | `/Users/devin/dsh-fleet57-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh57-memlight-profile/home/.dsh/profiles/desktop` |
| 20736 | 20729 | 203.9 | node | `node /tmp/dsh57-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.mjs /tmp/dsh57-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payloa` |
| 20808 | 20736 | 670.4 | npm | `npm install zod@4.6.6 @js-temporal/polyfill@0.5.1 rrule@2.8.1 mime-types@3.0.2 @vscode/ripgrep@1.18.0 node-addon-require-builtin@0.1.10 yaml@2.9.0 semver@7.8.5 resolve.ex` |

Quiescent-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 20725 | 20722 | 94.5 | dsh-gpui | `/Users/devin/dsh-fleet57-runtime/dsh-gpui` |
| 20729 | 20725 | 70.1 | dsh | `/Users/devin/dsh-fleet57-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh57-memlight-profile/home/.dsh/profiles/desktop` |
| 21339 | 20729 | 212.5 | node | `node --import /tmp/dsh57-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:readline';\012im` |

Light-use-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 20725 | 20722 | 95.0 | dsh-gpui | `/Users/devin/dsh-fleet57-runtime/dsh-gpui` |
| 20729 | 20725 | 70.1 | dsh | `/Users/devin/dsh-fleet57-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh57-memlight-profile/home/.dsh/profiles/desktop` |
| 21339 | 20729 | 212.5 | node | `node --import /tmp/dsh57-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:readline';\012im` |


## Pass/fail matrix

| check | result | detail |
|---|---|---|
| binaries_exist_and_match_manifest | PASS | sha256 exact match for both runtime binaries and manifest candidate commit exact |
| backend_ready | PASS | desktop backend log contained backend Ready |
| boot_startup_peak_under_150mib | FAIL | startup peak 972.2 MiB at 2026-11-29T13:56:09Z (12360ms) vs 150 MiB budget |
| whole_app_rss_base_under_150mib | FAIL | quiescent final 377.1 MiB and quiescent peak 377.1 MiB vs 150 MiB budget; breakdown {'dsh-gpui': 94.5, 'dsh-host': 70.1, 'node-worker': 212.5} |
| whole_app_rss_light_use_under_150mib | FAIL | light-use peak 377.6 MiB vs 150 MiB budget; final 377.6 MiB |
| quiescent_growth_under_16mib | PASS | 0.1 MiB growth from first to last quiescent sample |
| process_tree_cleanup | PASS | 0 remaining processes after SIGTERM teardown |
| no_legacy_npm_payload_boot_work | FAIL | npm/materializer evidence rows=28; legacy_payload_kib=737448 |

## fleet45 defect classification

| fleet45 defect | classification | reason |
|---|---|---|
| MEM-BASE-1 | residual | same 150 MiB whole-process-tree failure is directly measured at exact 4265dcae candidate |
| MEM-BASE-2 | residual | runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists |

fleet45 baseline: startup peak `910.5` MiB, quiescent final `313.6` MiB, light-use peak `314.0` MiB. fleet45/fleet56 artifacts were comparative input only; verdicts here come from exact 4265dcae runtime/source evidence in this directory.

## fleet56 immediate-baseline comparison

| fleet56 defect | classification | change | exact comparison |
|---|---|---|---|
| MEM-BASE-1 | residual | changed magnitude | startup peak 903.6→972.2 MiB; quiescent final 371.0→377.1 MiB; light-use peak 371.5→377.6 MiB at exact 4265dcae |
| MEM-BASE-2 | residual | same materialization path; implementation blobs byte-identical | npm/materializer rows 38→28; fleet56 legacy payload 737448 KiB→current 737448 KiB; candidate-vs-fleet56-static-diff.txt records byte-identical memory-relevant implementation blobs |

## Defects

- **MEM-BASE-1** (P1, residual): Fresh-boot base/light-use process-tree RSS remains above the 150 MiB budget (startup peak 972.2 MiB, quiescent final 377.1 MiB, light-use peak 377.6 MiB)
  - reproduction: Run lock-runner.py. It serializes /tmp/dsh57-runtime-lock, launches /Users/devin/dsh-fleet57-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh-central-baea, drives light use, then samples external process-tree RSS with memory_gate.py.
  - evidence: analysis.json startup_peak/quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps
  - fleet45 overlap: residual; comparison: fleet45 startup peak 910.5 MiB, quiescent final 313.6 MiB, light peak 314.0 MiB; 4265dcae startup peak 972.2 MiB, quiescent final 377.1 MiB, light peak 377.6 MiB. 4265dcae steady breakdown {'dsh-gpui': 94.5, 'dsh-host': 70.1, 'node-worker': 212.5}.
- **MEM-BASE-2** (P1, residual): Fresh-profile boot still performs legacy JavaScript payload/runtime Node/npm work (startup peak 972.2 MiB at 2026-11-29T13:56:09Z / 12360ms; legacy payload 737448 KiB; npm/materializer evidence rows 28)
  - reproduction: Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.
  - evidence: analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts
  - fleet45 overlap: residual; comparison: fleet45 startup peak 910.5 MiB, npm evidence rows 11, legacy payload 737448 KiB; 4265dcae startup peak 972.2 MiB, npm/materializer evidence rows 28, legacy payload 737448 KiB. Exact candidate source still materializes legacy payload through Node/PATH npm.

## Static and oracle comparison

No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark exists (oracle-search.txt). Mechanical oracle comparison used packaging/runtime contracts: apps/desktop/README.md lines 110,125,126-127 require independent/bundled runtimes, no system Node/pnpm dependency, complete production dependency tree, and exclusive executable package-state ownership. Exact candidate rust/apps/cli/src/profile_resolution.rs lines 24-41 collect admitted legacy entries and invoke materialize_legacy_payload during profile boot; lines 65-73 construct/register the Node bridge and RuntimeLegacyResolver; lines 275-316 default legacy payload materialization to PATH node; rust/apps/cli/src/legacy-payload-materializer.mjs lines 136-147 and 383-389 invoke PATH/default npm. candidate-vs-fleet56-static-diff.txt records that the profile-resolution/materializer/memory-harness blobs are byte-identical to immediate fleet56 candidate 71192adb. Memory target is exact candidate rust/migration/validation/memory-rss-harness/src/lib.rs lines 1-7 and 17-18 plus validation README lines 30-37: 150 MiB total RSS and 16 MiB quiescent growth using complete process-tree ps sampling.

## Commands, screenshots, serialization, and interference

Automated hover-grid, click, and typing events were delivered during the light-use window. The two light-use screenshots are byte-identical and show the Preview Notice modal still foregrounded; composer text insertion/deeper UI activation is not confirmed, so interaction depth is limited to focus/navigation/input-event delivery rather than an agent run. Base/startup/light-use process-tree RSS is measured independently of model/API availability.

Exact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. Runtime serialization used /tmp/dsh57-runtime-lock. The lane waited for existing owners without stealing their locks, acquired the mkdir lock before launch, wrote lane/pid owner files inside it, held it through measurement and teardown, and released it only after memory_gate.py terminated the owned process tree. Controller incident disclosure: the original waiter had already acquired the lane lock when a retry-controller cleanup was attempted; the duplicate waiter/spinner was killed, the already-running measurement continued under lane ownership, and the lane manually released its own lock after teardown. This is recorded in lock-wait.log and did not overlap another lane inside the lock. pre-existing-dsh-processes.txt records processes visible before launch. Measurement sums only descendants of this lane shell_pid; foreign fleet processes outside that tree are not counted. Lock acquire/release timestamps are in lock-wait.log and timestamps.log. Measured shell pid: `20725`.
