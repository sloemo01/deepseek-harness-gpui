# fleet60 memory-base-light evidence
Candidate commit: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`  
Runtime binary build time: `2026-11-29T15:20:18.665153+00:00`  
Launch time: `2026-11-29T15:34:06Z`  
Backend ready: `True` at `2026-11-29T15:34:23Z`  
Status: **FAIL**

## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
| dsh | 39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a | 2026-11-29T15:20:18.515532+00:00 | True |
| dsh-gpui | 15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892 | 2026-11-29T15:20:18.576134+00:00 | True |

## Exact RSS samples and timestamps

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
| startup peak | 2026-11-29T15:34:15Z elapsed=9250ms total=958.7 MiB shell=82.6 MiB descendants=876.1 MiB processes=4 |
| quiescent first | 2026-11-29T15:34:40Z elapsed=33923ms total=366.3 MiB shell=94.3 MiB descendants=272.0 MiB processes=3 |
| quiescent last | 2026-11-29T15:35:09Z elapsed=62464ms total=366.3 MiB shell=94.3 MiB descendants=272.0 MiB processes=3 |
| quiescent peak | 2026-11-29T15:34:40Z elapsed=33923ms total=366.3 MiB shell=94.3 MiB descendants=272.0 MiB processes=3 |
| light-use peak | 2026-11-29T15:35:17Z elapsed=70641ms total=378.1 MiB shell=106.0 MiB descendants=272.0 MiB processes=3 |
| light-use final | 2026-11-29T15:35:40Z elapsed=93666ms total=378.1 MiB shell=106.1 MiB descendants=272.0 MiB processes=3 |

Timing events (UTC): `{"gate_finished": "2026-11-29T15:35:43Z", "isolated_profile_removed": "2026-11-29T15:35:48Z", "light_use_composer_screenshot": "2026-11-29T15:35:16Z", "light_use_driving_start": "2026-11-29T15:35:09Z", "light_use_end_screenshot": "2026-11-29T15:35:20Z", "lock_acquired": "2026-11-29T15:34:06Z", "lock_released_by_lane": "2026-11-29T15:35:48Z"}`

Startup-peak process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 64892 | 64878 | 82.6 | dsh-gpui | `/Users/devin/dsh-fleet60-runtime/dsh-gpui` |
| 64983 | 64892 | 15.0 | dsh | `/Users/devin/dsh-fleet60-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh60-memlight-profile/home/.dsh/profiles/desktop` |
| 64994 | 64983 | 204.1 | node | `node /tmp/dsh60-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.mjs /tmp/dsh60-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payloa` |
| 65747 | 64994 | 657.0 | npm | `npm install zod@4.6.6 @js-temporal/polyfill@0.5.1 rrule@2.8.1 mime-types@3.0.2 @vscode/ripgrep@1.18.0 node-addon-require-builtin@0.1.10 yaml@2.9.0 semver@7.8.5 resolve.ex` |


Quiescent-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 64892 | 64878 | 94.3 | dsh-gpui | `/Users/devin/dsh-fleet60-runtime/dsh-gpui` |
| 64983 | 64892 | 70.8 | dsh | `/Users/devin/dsh-fleet60-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh60-memlight-profile/home/.dsh/profiles/desktop` |
| 71694 | 64983 | 201.2 | node | `node --import /tmp/dsh60-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:readline';\012im` |


Light-use-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 64892 | 64878 | 106.1 | dsh-gpui | `/Users/devin/dsh-fleet60-runtime/dsh-gpui` |
| 64983 | 64892 | 70.8 | dsh | `/Users/devin/dsh-fleet60-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh60-memlight-profile/home/.dsh/profiles/desktop` |
| 71694 | 64983 | 201.2 | node | `node --import /tmp/dsh60-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:readline';\012im` |


## Pass/fail matrix

| check | result | detail |
|---|---|---|
| binaries_exist_and_match_manifest | PASS | sha256 exact match for both runtime binaries and manifest candidate commit exact |
| backend_ready | PASS | desktop backend log contained backend Ready |
| boot_startup_peak_under_150mib | FAIL | startup peak 958.7 MiB at 2026-11-29T15:34:15Z (9250ms) vs 150 MiB budget |
| whole_app_rss_base_under_150mib | FAIL | quiescent final 366.3 MiB and quiescent peak 366.3 MiB vs 150 MiB budget; breakdown {'dsh-gpui': 94.3, 'dsh-host': 70.8, 'node-worker': 201.2} |
| whole_app_rss_light_use_under_150mib | FAIL | light-use peak 378.1 MiB vs 150 MiB budget; final 378.1 MiB |
| quiescent_growth_under_16mib | PASS | 0.0 MiB growth from first to last quiescent sample |
| process_tree_cleanup | PASS | 0 remaining processes after SIGTERM teardown |
| no_legacy_npm_payload_boot_work | FAIL | npm/materializer evidence rows=23; legacy_payload_kib=737448 |

## fleet45 defect classification

| fleet45 defect | classification | reason |
|---|---|---|
| MEM-BASE-1 | residual | same 150 MiB whole-process-tree failure is directly measured at exact d6e23593 candidate |
| MEM-BASE-2 | residual | runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists |

fleet45 numeric baseline is inherited only as prior evidence quoted by fleet58 (`startup peak 910.5 MiB, quiescent final 313.6 MiB, light-use peak 314.0 MiB`); verdicts here come from exact d6e23593 runtime/source evidence in this directory.

## fleet58 immediate complete baseline comparison

| fleet58 defect | classification | change | exact comparison |
|---|---|---|---|
| MEM-BASE-1 | residual | changed magnitude | startup peak 954.0→958.7 MiB; quiescent final 389.1→366.3 MiB; light-use peak 389.6→378.1 MiB at exact d6e23593 |
| MEM-BASE-2 | residual | same materialization path | npm/materializer rows 24→23; fleet58 legacy payload 737448 KiB→current 737448 KiB; profile-resolution/materializer blobs unchanged, JS bridge blobs changed per candidate-vs-fleet58-static-diff.txt |

## Defects

- **MEM-BASE-1** (P1, residual): Fresh-boot base/light-use process-tree RSS remains above the 150 MiB budget (startup peak 958.7 MiB, quiescent final 366.3 MiB, light-use peak 378.1 MiB)
  - reproduction: Run lock-runner.py. It serializes /tmp/dsh60-runtime-lock, launches /Users/devin/dsh-fleet60-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh-central-baea, drives light use, then samples external process-tree RSS with memory_gate.py.
  - evidence: analysis.json startup_peak/quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps
  - fleet45 overlap: residual; comparison: fleet58 evidence records fleet45 startup peak 910.5 MiB, quiescent final 313.6 MiB, light peak 314.0 MiB; exact d6e23593 measurement here is startup peak 958.7 MiB, quiescent final 366.3 MiB, light peak 378.1 MiB. Direct current evidence controls the classification.
- **MEM-BASE-2** (P1, residual): Fresh-profile boot still performs legacy JavaScript payload/runtime Node/npm work (startup peak 958.7 MiB at 2026-11-29T15:34:15Z / 9250ms; legacy payload 737448 KiB; npm/materializer evidence rows 23)
  - reproduction: Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.
  - evidence: analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts
  - fleet45 overlap: residual; comparison: fleet58 evidence records fleet45 npm evidence rows 11 and legacy payload 737448 KiB; exact d6e23593 rows 23, legacy payload 737448 KiB. Exact candidate source still materializes legacy payload through Node/PATH npm.

## Static and oracle comparison

No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark exists (oracle-search.txt). Mechanical oracle comparison used packaging/runtime contracts: apps/desktop/README.md lines 124-127 require release identity, no system Node/pnpm dependency, complete production dependency tree, and exclusive executable package-state ownership. Exact candidate rust/apps/cli/src/profile_resolution.rs lines 24-41 collect admitted legacy entries and invoke materialize_legacy_payload during profile boot; lines 65-73 construct/register the Node bridge and RuntimeLegacyResolver; lines 308-316 default legacy payload materialization to PATH node; rust/apps/cli/src/legacy-payload-materializer.mjs lines 136-147 and 383-389 invoke PATH/default npm. candidate-vs-fleet58-static-diff.txt records unchanged profile-resolution/materializer/memory-harness blobs and changed JS bridge blobs. Memory target is exact candidate rust/migration/validation/memory-rss-harness/src/lib.rs lines 1-7 and 17-18 plus validation README lines 30-37: 150 MiB total RSS and 16 MiB quiescent growth using complete process-tree ps sampling.

## Commands, screenshots, serialization, and interference

Automated attempted keyboard dismissal of the versioned welcome/preview notice, hover-grid, clicks, and typing events were delivered during the light-use window. The two light-use screenshots are byte-identical, so visible UI progression is not confirmed. The shell process RSS nevertheless rose from 94.3 MiB at quiescent-final to 106.0 MiB at light-use peak and 106.1 MiB at light-use final, so the delivered events reached the measured application. This is light GUI use, not a model/API agent run; base/startup/light-use process-tree RSS is measured independently of model/API availability.

Exact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. Runtime serialization used /tmp/dsh60-runtime-lock. The lane waited for existing owners without stealing their locks, acquired the mkdir lock before launch, wrote lane/pid owner files inside it, held it through measurement and teardown, and released it only after memory_gate.py terminated the owned process tree. pre-existing-dsh-processes.txt records processes visible before launch. Measurement sums only descendants of this lane shell_pid; foreign fleet processes outside that tree are not counted. Lock acquire/release timestamps are in lock-wait.log and timestamps.log. Measured shell pid: `64892`.
